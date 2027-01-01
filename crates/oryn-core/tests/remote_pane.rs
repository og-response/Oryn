mod common;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use oryn_core::batch::Progress;
use oryn_core::services::fs_transfer::sink::ProgressSink;
use oryn_core::services::fs_transfer::OverwritePolicy;
use oryn_core::services::remote::mount;
use oryn_core::services::remote::ops;
use oryn_core::services::remote::profile::{self, RemoteProfile};
use oryn_core::services::remote::session::RemoteSession;
use oryn_core::services::remote::transfer;
use oryn_core::vfs::{VfsRouter, VirtualFileSystem, CLOSED};
use parking_lot::Mutex;

use common::start_sshd;

fn fixture(served: &Path) {
    std::fs::create_dir_all(served.join("nested/deep")).unwrap();
    std::fs::write(served.join("hello.txt"), b"hello server").unwrap();
    std::fs::write(served.join("nested/deep/inside.txt"), b"deep bytes").unwrap();
}

#[test]
fn profiles_get_ids_and_a_mounted_server_folder_copies_out() {
    let root = tempfile::tempdir().unwrap();
    std::env::set_var("HOME", root.path().join("home"));
    std::env::set_var("ORYN_DATA_DIR", root.path().join("data"));
    profiles_get_ids_and_keep_them();
    a_saved_key_goes_when_the_address_changes();
    saved_servers_are_never_lost();
    what_a_newer_oryn_saved_is_kept();
    mounted_server_folder_copies_out(root.path());
    browsing_and_copy_edge_cases(&root.path().join("browse"));
    upload_edge_cases(&root.path().join("upload-edges"));
}

fn mounted_server_folder_copies_out(root: &Path) {
    let Some((_sshd, profile)) = start_sshd(root) else {
        return;
    };
    let served = root.join("served");
    fixture(&served);
    let session = RemoteSession::connect(&profile).unwrap();
    mount::mount(&profile.id, &profile.name, Arc::new(Mutex::new(session)));
    let router = VfsRouter::new();
    let folder = mount::remote_path(&profile.id, &served.to_string_lossy())
        .to_string_lossy()
        .into_owned();

    #[cfg(unix)]
    std::os::unix::fs::symlink("nested", served.join("dirlink")).unwrap();
    let listing = router.read_dir(&folder).unwrap();
    let names: Vec<String> = listing.iter().map(|item| item.base.clone()).collect();
    assert_eq!(
        names,
        vec![
            "dirlink".to_string(),
            "nested".to_string(),
            "hello.txt".to_string()
        ]
    );
    assert!(
        listing[0].is_dir,
        "a link to a folder is listed as a folder"
    );

    let out = root.join("out");
    std::fs::create_dir_all(&out).unwrap();
    router
        .extract_to(&format!("{folder}/hello.txt"), &out.join("hello.txt"))
        .unwrap();
    assert_eq!(
        std::fs::read(out.join("hello.txt")).unwrap(),
        b"hello server"
    );

    let copied = router
        .copy_dir_out(
            &format!("{folder}/nested"),
            &out.join("nested"),
            true,
            &|| false,
        )
        .unwrap();
    assert_eq!(copied, 1);
    assert_eq!(
        std::fs::read(out.join("nested/deep/inside.txt")).unwrap(),
        b"deep bytes"
    );

    #[cfg(unix)]
    {
        symlink_copy_checks(&router, &folder, root);
        streaming_cancel_checks(&router, &folder, root);
    }
    a_server_folder_takes_uploads_clashes_and_removals(&root.join("uploads"));
    an_upload_cancelled_mid_file_leaves_no_partial_file(&root.join("cancelled"));

    mount::unmount(&profile.id);
    let err = router.read_dir(&folder).unwrap_err();
    assert!(err
        .to_string()
        .contains("connection to this server was closed"));
}

#[cfg(unix)]
fn symlink_copy_checks(router: &VfsRouter, folder: &str, root: &Path) {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let served = root.join("served");
    let links = served.join("links");
    std::fs::create_dir_all(links.join("data")).unwrap();
    std::fs::create_dir_all(links.join("other")).unwrap();
    std::fs::write(links.join("data/a.txt"), "a bytes").unwrap();
    std::fs::write(links.join("other/b.txt"), "b bytes").unwrap();
    symlink("../other", links.join("data/link")).unwrap();
    symlink("../other/b.txt", links.join("data/fl")).unwrap();
    symlink("nowhere", links.join("data/dead")).unwrap();
    symlink("../data", links.join("other/back")).unwrap();
    std::fs::write(links.join("data/locked.txt"), "secret").unwrap();
    std::fs::set_permissions(
        links.join("data/locked.txt"),
        std::fs::Permissions::from_mode(0o000),
    )
    .unwrap();

    let secret = links.join("secret");
    std::fs::create_dir_all(&secret).unwrap();
    std::fs::write(secret.join("x"), "x").unwrap();
    std::fs::create_dir_all(links.join("perm")).unwrap();
    symlink("../secret/x", links.join("perm/ln")).unwrap();
    symlink("nowhere", links.join("perm/dead")).unwrap();
    std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(0o000)).unwrap();

    let out = root.join("linked-out");
    std::fs::create_dir_all(&out).unwrap();
    let err = router
        .copy_dir_out(
            &format!("{folder}/links/data"),
            &out.join("data"),
            true,
            &|| false,
        )
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("locked.txt"),
        "error should name the item: {err}"
    );
    assert_eq!(std::fs::read(out.join("data/a.txt")).unwrap(), b"a bytes");
    assert_eq!(
        std::fs::read(out.join("data/link/b.txt")).unwrap(),
        b"b bytes"
    );
    assert_eq!(std::fs::read(out.join("data/fl")).unwrap(), b"b bytes");
    assert_eq!(
        std::fs::read_link(out.join("data/dead")).unwrap(),
        Path::new("nowhere"),
        "a link to nothing on the server stays a link"
    );
    assert!(!out.join("data/link/back").exists());

    let filled = root.join("filled-out");
    std::fs::create_dir_all(filled.join("data/dead")).unwrap();
    std::fs::write(filled.join("data/dead/mine.txt"), "mine").unwrap();
    let err = router
        .copy_dir_out(
            &format!("{folder}/links/data"),
            &filled.join("data"),
            true,
            &|| false,
        )
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("dead:"),
        "a link that cannot land is named: {err}"
    );
    assert_eq!(
        std::fs::read_to_string(filled.join("data/dead/mine.txt")).unwrap(),
        "mine"
    );

    let perm_out = root.join("perm-out");
    std::fs::create_dir_all(&perm_out).unwrap();
    let err = router
        .copy_dir_out(
            &format!("{folder}/links/perm"),
            &perm_out.join("perm"),
            true,
            &|| false,
        )
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("ln:"),
        "a link that fails another way is named: {err}"
    );
    assert!(
        !err.contains("dead"),
        "a dangling link is skipped silently: {err}"
    );

    std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(0o700)).unwrap();
    std::fs::set_permissions(
        links.join("data/locked.txt"),
        std::fs::Permissions::from_mode(0o600),
    )
    .unwrap();
}

#[cfg(unix)]
fn streaming_cancel_checks(router: &VfsRouter, folder: &str, root: &Path) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let big = root.join("served").join("big");
    std::fs::create_dir_all(&big).unwrap();
    let full = vec![7u8; 4 * 1024 * 1024];
    std::fs::write(big.join("big.bin"), &full).unwrap();

    let out = root.join("big-out");
    std::fs::create_dir_all(&out).unwrap();
    let calls = AtomicUsize::new(0);
    let cancel_soon = || calls.fetch_add(1, Ordering::SeqCst) >= 3;
    let _ = router.copy_dir_out(
        &format!("{folder}/big"),
        &out.join("big"),
        true,
        &cancel_soon,
    );
    let copied = std::fs::metadata(out.join("big/big.bin"))
        .map(|m| m.len())
        .unwrap_or(0);
    assert!(
        copied < full.len() as u64,
        "a cancelled folder copy stops mid-file, copied {copied}"
    );

    let whole = root.join("whole.bin");
    router
        .extract_to_with(&format!("{folder}/big/big.bin"), &whole, &|| false)
        .unwrap();
    assert_eq!(std::fs::read(&whole).unwrap(), full);

    let calls = AtomicUsize::new(0);
    let cancel_soon = || calls.fetch_add(1, Ordering::SeqCst) >= 3;
    let partial = root.join("partial.bin");
    assert!(router
        .extract_to_with(&format!("{folder}/big/big.bin"), &partial, &cancel_soon)
        .is_err());
    assert!(
        !partial.exists(),
        "a cancelled single-file copy leaves no partial file"
    );

    let calls = AtomicUsize::new(0);
    let cancel_soon = || calls.fetch_add(1, Ordering::SeqCst) >= 3;
    let older = root.join("older.bin");
    std::fs::write(&older, "the old file").unwrap();
    assert!(router
        .extract_to_with(&format!("{folder}/big/big.bin"), &older, &cancel_soon)
        .is_err());
    assert_eq!(
        std::fs::read_to_string(&older).unwrap(),
        "the old file",
        "a cancelled replace keeps the old file"
    );
    assert_eq!(
        std::fs::read_dir(root)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().ends_with(".oryn-part"))
            .count(),
        0
    );
    router
        .extract_to_with(&format!("{folder}/big/big.bin"), &older, &|| false)
        .unwrap();
    assert_eq!(std::fs::read(&older).unwrap(), full);
}

fn profiles_get_ids_and_keep_them() {
    let fresh = RemoteProfile {
        name: "fresh".into(),
        host: "fresh.example".into(),
        ..RemoteProfile::default()
    };
    let saved = profile::save_profile(fresh).unwrap();
    let id = saved.last().unwrap().id.clone();
    assert!(!id.is_empty());
    assert!(!id.contains('/'));
    assert_eq!(profile::load_profiles().unwrap().last().unwrap().id, id);

    let path = profile::get_profiles_file_path().unwrap();
    let legacy = r#"[{"id":"","name":"legacy","host":"old.example","port":22,"username":"me","auth_type":"Password"}]"#;
    std::fs::write(&path, legacy).unwrap();
    let first = profile::load_profiles().unwrap()[0].id.clone();
    assert!(!first.is_empty());
    assert_eq!(profile::load_profiles().unwrap()[0].id, first);

    std::fs::write(&path, legacy).unwrap();
    set_mode(&path, 0o444);
    let read_only = profile::load_profiles().expect("loading must not fail when saving fails");
    assert!(!read_only[0].id.is_empty());
    set_mode(&path, 0o600);
}

fn a_saved_key_goes_when_the_address_changes() {
    let mut server = RemoteProfile {
        id: "pinned".into(),
        host: "one.example".into(),
        expected_fingerprint: Some("SHA256:abc".into()),
        ..RemoteProfile::default()
    };
    let mut saved = |change: fn(&mut RemoteProfile)| {
        change(&mut server);
        let all = profile::save_profile(server.clone()).unwrap();
        let saved = all.into_iter().find(|p| p.id == "pinned").unwrap();
        saved.expected_fingerprint
    };
    assert!(saved(|_| {}).is_some());
    assert!(saved(|p| p.expected_fingerprint = None).is_some());
    let back = |p: &mut RemoteProfile| {
        p.host = "two.example".into();
        p.expected_fingerprint = Some("SHA256:abc".into());
    };
    assert!(saved(back).is_none());
}

/// Every way to save fails, and the file stays as it is.
fn assert_not_saved_over(path: &Path) {
    let before = std::fs::read(path).ok();
    assert!(profile::load_profiles().is_err());
    assert!(profile::save_profile(RemoteProfile::default()).is_err());
    assert!(profile::delete_profile("pinned").is_err());
    assert_eq!(std::fs::read(path).ok(), before);
}

fn saved_servers_are_never_lost() {
    let path = profile::get_profiles_file_path().unwrap();
    let whole = std::fs::read(&path).unwrap();
    let bad = path.with_file_name("remote_profiles.json.bad");
    std::fs::write(&bad, "an earlier one").unwrap();
    // The second is what another Oryn that is saving right now may leave for a moment.
    for damaged in [r#"[{"id":"a","name":"Box","password":"kept"#, "", "{}"] {
        std::fs::write(&path, damaged).unwrap();
        assert_not_saved_over(&path);
    }
    assert_eq!(std::fs::read_to_string(&bad).unwrap(), "an earlier one");
    std::fs::remove_file(&bad).unwrap();
    std::fs::write(&path, whole).unwrap();

    #[cfg(unix)]
    {
        use std::os::unix::fs::{symlink, PermissionsExt};
        profile::save_profile(RemoteProfile::default()).unwrap();
        let mode = |path: &Path| path.metadata().unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&path), 0o600, "only the user may read passwords");
        set_mode(&path, 0o000);
        if std::fs::read(&path).is_err() {
            assert_not_saved_over(&path);
        }
        set_mode(&path, 0o600);

        let real = path.with_file_name("linked.json");
        std::fs::rename(&path, &real).unwrap();
        symlink(&real, &path).unwrap();
        let count = profile::load_profiles().unwrap().len();
        profile::save_profile(RemoteProfile::default()).unwrap();
        assert!(path.symlink_metadata().unwrap().is_symlink());
        assert_eq!(profile::load_profiles().unwrap().len(), count + 1);
        assert_eq!(mode(&real), 0o600);

        let away = path.with_file_name("away.json");
        std::fs::rename(&real, &away).unwrap();
        assert_not_saved_over(&path);
        assert!(path.symlink_metadata().unwrap().is_symlink());
        assert!(!real.exists());
        std::fs::remove_file(&path).unwrap();
        std::fs::rename(&away, &path).unwrap();
    }

    let names: Vec<_> = std::fs::read_dir(path.parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names, ["remote_profiles.json"], "no other files are left");
}

fn what_a_newer_oryn_saved_is_kept() {
    let path = profile::get_profiles_file_path().unwrap();
    let nas = r#"{"id":"nas","protocol":"Smb","share": [1.50, "x"],"password":"kept"}"#;
    let own = r#"{"id":"own","name":"Box","host":"h","port":22,"username":"u","auth_type":"Agent","password":"p","zeta":123456789012345678901234567890,"huge":1e999,"alpha":1.10,"ask":true}"#;
    std::fs::write(&path, format!("[{nas},{own}]")).unwrap();
    let mut listed = profile::load_profiles().unwrap();
    assert_eq!(listed.len(), 1);
    let mut server = listed.remove(0);
    server.name = "renamed".into();
    server.password = None;
    assert_eq!(profile::save_profile(server).unwrap().len(), 1);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(nas), "{text}");
    let unknown = r#""zeta":123456789012345678901234567890,"huge":1e999,"alpha":1.10,"ask":true"#;
    assert!(text.contains(unknown), "{text}");
    assert!(text.contains("renamed") && !text.contains("Box"), "{text}");
    assert!(
        !text.contains(r#""p""#),
        "a password that is taken away goes"
    );
    let mut server = profile::load_profiles().unwrap().remove(0);
    server.password = Some("typed".into());
    server.passphrase = Some("typed".into());
    assert_eq!(profile::save_profile(server).unwrap()[0].password, None);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(nas) && !text.contains("typed"), "{text}");
    assert!(profile::delete_profile("own").unwrap().is_empty());
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(nas) && !text.contains("renamed"), "{text}");
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: u32) {}

fn assert_only_names(dir: &Path, expected: &[&str]) {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    let mut want: Vec<String> = expected.iter().map(|s| s.to_string()).collect();
    want.sort();
    let stray: Vec<&String> = names.iter().filter(|n| !want.contains(n)).collect();
    assert!(stray.is_empty(), "unexpected server entries {stray:?}");
}

fn isolate_home(root: &Path) {
    std::env::set_var("HOME", root.join("home"));
    std::env::set_var("ORYN_DATA_DIR", root.join("data"));
}

fn mount_profile(profile: &RemoteProfile) {
    let session = RemoteSession::connect(profile).unwrap();
    mount::mount(&profile.id, &profile.name, Arc::new(Mutex::new(session)));
}

fn a_server_folder_takes_uploads_clashes_and_removals(root: &Path) {
    std::fs::create_dir_all(root).unwrap();
    isolate_home(&root.join("home"));
    let Some((_sshd, mut profile)) = start_sshd(root) else {
        return;
    };
    profile.id = "itest-upload".into();
    let served = root.join("served");
    std::fs::create_dir_all(&served).unwrap();
    mount_profile(&profile);
    let dir = served.to_string_lossy().into_owned();
    let local = root.join("local");
    std::fs::create_dir_all(local.join("tree/inner")).unwrap();
    std::fs::write(local.join("a.txt"), "alpha").unwrap();
    std::fs::write(local.join("tree/inner/b.txt"), "bravo").unwrap();
    let id = profile.id.clone();
    let up = |sources: &[PathBuf], policy, renames: &[(PathBuf, String)]| {
        transfer::upload(&id, sources, &dir, policy, renames, &Progress::default())
    };

    let out = up(
        &[local.join("a.txt"), local.join("tree")],
        OverwritePolicy::Overwrite,
        &[],
    );
    assert_eq!(out.report.done, 2);
    assert!(out.report.failed.is_empty(), "{:?}", out.report.failed);
    assert_eq!(out.landed, vec![local.join("a.txt"), local.join("tree")]);
    assert_eq!(out.sent[0].files, vec![local.join("a.txt")]);
    assert_eq!(out.sent[1].files, vec![local.join("tree/inner/b.txt")]);
    assert_eq!(
        out.sent[1].folders,
        vec![local.join("tree/inner"), local.join("tree")]
    );
    assert_eq!(
        std::fs::read_to_string(served.join("a.txt")).unwrap(),
        "alpha"
    );
    assert_eq!(
        std::fs::read_to_string(served.join("tree/inner/b.txt")).unwrap(),
        "bravo"
    );

    std::fs::write(local.join("a.txt"), "alpha 2").unwrap();
    let skip = up(&[local.join("a.txt")], OverwritePolicy::Skip, &[]);
    assert_eq!(skip.report.skipped, 1);
    assert!(skip.landed.is_empty());
    assert_eq!(
        std::fs::read_to_string(served.join("a.txt")).unwrap(),
        "alpha"
    );

    let keep = up(&[local.join("a.txt")], OverwritePolicy::KeepBoth, &[]);
    assert_eq!(keep.landed, vec![local.join("a.txt")]);
    assert_eq!(
        std::fs::read_to_string(served.join("a.txt")).unwrap(),
        "alpha"
    );
    assert_eq!(
        std::fs::read_to_string(served.join("a (2).txt")).unwrap(),
        "alpha 2"
    );

    let over = up(&[local.join("a.txt")], OverwritePolicy::Overwrite, &[]);
    assert_eq!(over.report.done, 1);
    assert_only_names(&served, &["a.txt", "a (2).txt", "tree"]);
    assert_eq!(
        std::fs::read_to_string(served.join("a.txt")).unwrap(),
        "alpha 2"
    );

    let stamp = |path: PathBuf, secs: u64| {
        std::fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH + Duration::from_secs(secs))
            .unwrap();
    };
    std::fs::write(local.join("a.txt"), "alpha 3").unwrap();
    stamp(local.join("a.txt"), 1_000);
    let older = up(&[local.join("a.txt")], OverwritePolicy::ReplaceIfNewer, &[]);
    assert_eq!(older.report.skipped, 1);
    assert!(older.landed.is_empty());
    assert_eq!(
        std::fs::read_to_string(served.join("a.txt")).unwrap(),
        "alpha 2"
    );
    stamp(local.join("a.txt"), 4_000_000_000_u64);
    let newer = up(&[local.join("a.txt")], OverwritePolicy::ReplaceIfNewer, &[]);
    assert_eq!(newer.report.done, 1);
    assert_eq!(newer.landed, vec![local.join("a.txt")]);
    assert_eq!(
        std::fs::read_to_string(served.join("a.txt")).unwrap(),
        "alpha 3"
    );

    std::fs::write(local.join("tree/inner/b.txt"), "bravo 2").unwrap();
    stamp(local.join("tree/inner/b.txt"), 1_000);
    let folder_old = up(&[local.join("tree")], OverwritePolicy::ReplaceIfNewer, &[]);
    assert_eq!(folder_old.report.skipped, 1);
    assert_eq!(
        std::fs::read_to_string(served.join("tree/inner/b.txt")).unwrap(),
        "bravo"
    );
    stamp(local.join("tree/inner/b.txt"), 4_000_000_000_u64);
    let folder_new = up(&[local.join("tree")], OverwritePolicy::ReplaceIfNewer, &[]);
    assert_eq!(folder_new.landed, vec![local.join("tree")]);
    assert_eq!(
        std::fs::read_to_string(served.join("tree/inner/b.txt")).unwrap(),
        "bravo 2"
    );

    let renamed = up(
        &[local.join("a.txt")],
        OverwritePolicy::Skip,
        &[(local.join("a.txt"), "renamed.txt".into())],
    );
    assert_eq!(renamed.landed, vec![local.join("a.txt")]);
    assert_eq!(
        std::fs::read_to_string(served.join("renamed.txt")).unwrap(),
        "alpha 3"
    );

    std::fs::write(served.join("tree/extra.txt"), "extra").unwrap();
    let merged = up(&[local.join("tree")], OverwritePolicy::Skip, &[]);
    assert!(
        merged.landed.is_empty(),
        "a folder with a skipped file stays local"
    );
    assert_eq!(merged.report.skipped, 1);
    assert_eq!(
        std::fs::read_to_string(served.join("tree/extra.txt")).unwrap(),
        "extra"
    );

    let folder_copy = up(&[local.join("tree")], OverwritePolicy::KeepBoth, &[]);
    assert_eq!(folder_copy.landed, vec![local.join("tree")]);
    assert_eq!(
        std::fs::read_to_string(served.join("tree (2)/inner/b.txt")).unwrap(),
        "bravo 2"
    );

    assert_eq!(
        transfer::conflicts(&id, &dir, &["a.txt".into(), "missing.txt".into()]).unwrap(),
        vec!["a.txt".to_string()]
    );

    let clashes = transfer::clashes(
        &id,
        &dir,
        &[
            local.join("a.txt"),
            local.join("tree"),
            local.join("nothing"),
        ],
    )
    .unwrap();
    let names: Vec<&str> = clashes.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["a.txt", "tree"]);
    assert_eq!(clashes[0].existing.size, 7);
    assert!(clashes[0].existing.modified.is_some());
    assert_eq!(clashes[0].newer, oryn_core::clash::Side::Incoming);
    assert!(clashes[1].existing.is_dir && clashes[1].incoming.is_dir);

    #[cfg(unix)]
    {
        let mixed = local.join("mixed");
        std::fs::create_dir_all(&mixed).unwrap();
        std::fs::write(mixed.join("ok.txt"), "fine").unwrap();
        std::fs::write(mixed.join("locked.txt"), "secret").unwrap();
        set_mode(&mixed.join("locked.txt"), 0o000);
        std::fs::write(local.join("after.txt"), "after").unwrap();
        let partial = up(
            &[mixed.clone(), local.join("after.txt")],
            OverwritePolicy::Overwrite,
            &[],
        );
        assert_eq!(
            partial.report.failed.len(),
            1,
            "{:?}",
            partial.report.failed
        );
        assert_eq!(partial.report.failed[0].0, "mixed");
        assert!(partial.report.failed[0].1.contains("locked.txt"));
        assert_eq!(partial.landed, vec![local.join("after.txt")]);
        assert_eq!(
            std::fs::read_to_string(served.join("mixed/ok.txt")).unwrap(),
            "fine"
        );
        assert_eq!(
            std::fs::read_to_string(served.join("after.txt")).unwrap(),
            "after"
        );
    }

    let cancelled = Progress::default();
    cancelled.cancel();
    let none = transfer::upload(
        &id,
        &[local.join("a.txt")],
        &dir,
        OverwritePolicy::Overwrite,
        &[],
        &cancelled,
    );
    assert!(none.report.cancelled);
    assert!(none.landed.is_empty());

    let removed = transfer::remove(&id, &[format!("{dir}/tree (2)")]);
    assert!(removed.is_empty(), "{removed:?}");
    assert!(!served.join("tree (2)").exists());
    let missing = transfer::remove(&id, &[format!("{dir}/nope")]);
    assert_eq!(missing.len(), 1);
    assert!(served.join("tree").exists(), "other folders are left alone");

    mount::unmount(&id);
}

struct CancelAfterFiles {
    files: AtomicUsize,
    limit: usize,
}

impl ProgressSink for CancelAfterFiles {
    fn emit(&self, payload: serde_json::Value) {
        if payload["type"] == "file" {
            self.files.fetch_add(1, Ordering::SeqCst);
        }
    }

    fn is_aborted(&self) -> bool {
        self.files.load(Ordering::SeqCst) >= self.limit
    }
}

fn an_upload_cancelled_mid_file_leaves_no_partial_file(root: &Path) {
    std::fs::create_dir_all(root).unwrap();
    isolate_home(&root.join("home"));
    let Some((_sshd, mut profile)) = start_sshd(root) else {
        return;
    };
    profile.id = "itest-cancel".into();
    let served = root.join("served");
    std::fs::create_dir_all(&served).unwrap();
    mount_profile(&profile);
    let local = root.join("local");
    std::fs::create_dir_all(&local).unwrap();
    std::fs::write(local.join("big.bin"), vec![7u8; 4 * 1024 * 1024]).unwrap();
    std::fs::write(served.join("keep.bin"), "old").unwrap();
    std::fs::write(local.join("keep.bin"), vec![8u8; 4 * 1024 * 1024]).unwrap();
    let sink = CancelAfterFiles {
        files: AtomicUsize::new(0),
        limit: 3,
    };

    let out = transfer::upload(
        &profile.id,
        &[local.join("big.bin")],
        &served.to_string_lossy(),
        OverwritePolicy::Overwrite,
        &[],
        &sink,
    );

    assert!(out.report.cancelled);
    assert!(out.landed.is_empty());
    assert!(
        !served.join("big.bin").exists(),
        "a cancelled upload leaves no partial file"
    );
    let cancelled_overwrite = transfer::upload(
        &profile.id,
        &[local.join("keep.bin")],
        &served.to_string_lossy(),
        OverwritePolicy::Overwrite,
        &[],
        &CancelAfterFiles {
            files: AtomicUsize::new(0),
            limit: 3,
        },
    );
    assert!(cancelled_overwrite.report.cancelled);
    assert_eq!(
        std::fs::read_to_string(served.join("keep.bin")).unwrap(),
        "old",
        "a cancelled overwrite keeps the old server file"
    );
    assert_only_names(&served, &["keep.bin"]);
    mount::unmount(&profile.id);
}

fn browsing_and_copy_edge_cases(root: &Path) {
    std::fs::create_dir_all(root).unwrap();
    isolate_home(&root.join("home"));
    let Some((_sshd, mut profile)) = start_sshd(root) else {
        return;
    };
    profile.id = "itest-browse".into();
    let served = root.join("served");
    fixture(&served);
    std::fs::create_dir_all(served.join("Alpha")).unwrap();
    std::fs::write(served.join("zeta.txt"), "z").unwrap();
    std::fs::write(served.join("beta.txt"), "b").unwrap();
    mount_profile(&profile);
    let router = VfsRouter::new();
    let served_text = served.to_string_lossy().into_owned();
    let folder = mount::remote_path(&profile.id, &served_text)
        .to_string_lossy()
        .into_owned();

    let session = RemoteSession::connect(&profile).unwrap();
    let listing = ops::list_dir(&session, &served_text).unwrap();
    assert!(listing.ok);
    let rows: Vec<(&str, bool)> = listing
        .items
        .iter()
        .map(|item| (item.base.as_str(), item.is_dir))
        .collect();
    assert_eq!(
        rows,
        vec![
            ("Alpha", true),
            ("nested", true),
            ("beta.txt", false),
            ("hello.txt", false),
            ("zeta.txt", false),
        ]
    );

    let out = root.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let missing = router
        .copy_dir_out(
            &format!("{folder}/absent"),
            &out.join("absent"),
            true,
            &|| false,
        )
        .unwrap_err()
        .to_string();
    assert!(missing.contains("Could not copy"), "{missing}");

    let calm = out.join("calm");
    let none = router
        .copy_dir_out(&format!("{folder}/nested"), &calm, true, &|| true)
        .unwrap();
    assert_eq!(none, 0);
    assert!(
        !calm.join("deep").exists(),
        "a cancelled walk copies nothing"
    );

    let mut tower = served.join("tower");
    for _ in 0..66 {
        tower.push("d");
    }
    std::fs::create_dir_all(&tower).unwrap();
    let too_deep = router
        .copy_dir_out(
            &format!("{folder}/tower"),
            &out.join("tower"),
            true,
            &|| false,
        )
        .unwrap_err()
        .to_string();
    assert!(
        too_deep.contains("folders are nested too deep"),
        "{too_deep}"
    );

    let rooms = served.join("rooms");
    std::fs::create_dir_all(rooms.join("locked")).unwrap();
    std::fs::write(rooms.join("open.txt"), "open").unwrap();
    std::fs::write(rooms.join("locked/hidden.txt"), "hidden").unwrap();
    set_mode(&rooms.join("locked"), 0o000);
    let rooms_out = out.join("rooms");
    let unreadable = router
        .copy_dir_out(&format!("{folder}/rooms"), &rooms_out, true, &|| false)
        .unwrap_err()
        .to_string();
    set_mode(&rooms.join("locked"), 0o755);
    assert!(unreadable.contains("locked:"), "{unreadable}");
    assert_eq!(std::fs::read(rooms_out.join("open.txt")).unwrap(), b"open");

    let blocked = out.join("blocked");
    std::fs::create_dir_all(&blocked).unwrap();
    std::fs::write(blocked.join("deep"), "a file where a folder must go").unwrap();
    let blocked_err = router
        .copy_dir_out(&format!("{folder}/nested"), &blocked, true, &|| false)
        .unwrap_err()
        .to_string();
    assert!(blocked_err.contains("deep:"), "{blocked_err}");

    #[cfg(unix)]
    {
        let gate = served.join("gate");
        std::fs::create_dir_all(gate.join("child")).unwrap();
        std::fs::write(gate.join("child/x.txt"), "x").unwrap();
        set_mode(&gate, 0o000);
        let gated = router
            .copy_dir_out(
                &format!("{folder}/gate/child"),
                &out.join("gated"),
                true,
                &|| false,
            )
            .unwrap_err()
            .to_string();
        set_mode(&gate, 0o755);
        assert!(gated.contains("permission denied"), "{gated}");

        let hall = served.join("hall");
        std::fs::create_dir_all(hall.join("first")).unwrap();
        std::fs::create_dir_all(hall.join("second")).unwrap();
        let sealed_hall = hall.clone();
        let seal_before_each_entry = || {
            set_mode(&sealed_hall, 0o000);
            false
        };
        let sealed_err = router
            .copy_dir_out(
                &format!("{folder}/hall"),
                &out.join("hall"),
                true,
                &seal_before_each_entry,
            )
            .unwrap_err()
            .to_string();
        set_mode(&hall, 0o755);
        assert!(
            sealed_err.contains("first: ") && sealed_err.contains("permission denied"),
            "{sealed_err}"
        );
        assert!(sealed_err.contains("second: "), "{sealed_err}");
    }

    mount::unmount(&profile.id);
}

fn upload_edge_cases(root: &Path) {
    std::fs::create_dir_all(root).unwrap();
    isolate_home(&root.join("home"));
    let Some((_sshd, mut profile)) = start_sshd(root) else {
        return;
    };
    profile.id = "itest-edges".into();
    let served = root.join("served");
    std::fs::create_dir_all(&served).unwrap();
    mount_profile(&profile);
    let id = profile.id.clone();
    let dir = served.to_string_lossy().into_owned();
    let local = root.join("local");
    std::fs::create_dir_all(local.join("tree/inner")).unwrap();
    std::fs::write(local.join("a.txt"), "alpha").unwrap();
    std::fs::write(local.join("tree/inner/b.txt"), "bravo").unwrap();
    let all = Progress::default();
    let overwrite = OverwritePolicy::Overwrite;

    let unknown = transfer::upload(
        "no-such-server",
        &[local.join("a.txt")],
        &dir,
        overwrite,
        &[],
        &all,
    );
    assert_eq!(unknown.report.failed.len(), 1);
    assert_eq!(unknown.report.failed[0].0, dir);
    assert_eq!(unknown.report.failed[0].1, CLOSED);
    assert_eq!(
        transfer::remove("no-such-server", &[format!("{dir}/x")]),
        vec![("no-such-server".to_string(), CLOSED.to_string())]
    );

    let absent = transfer::upload(
        &id,
        &[local.join("a.txt")],
        &format!("{dir}/absent"),
        overwrite,
        &[],
        &all,
    );
    assert_eq!(absent.report.failed.len(), 1);
    assert!(absent.landed.is_empty());

    let missing = transfer::upload(&id, &[local.join("nope.txt")], &dir, overwrite, &[], &all);
    assert_eq!(missing.report.failed.len(), 1);
    assert_eq!(missing.report.failed[0].0, "nope.txt");

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(local.join("tree"), local.join("tree-link")).unwrap();
        let linked = transfer::upload(&id, &[local.join("tree-link")], &dir, overwrite, &[], &all);
        assert_eq!(linked.report.failed.len(), 1);
        assert_eq!(
            linked.report.failed[0].1,
            "links to folders are not uploaded"
        );
        assert!(!served.join("tree-link").exists());

        let pipe = local.join("pipe");
        assert!(std::process::Command::new("mkfifo")
            .arg(&pipe)
            .status()
            .unwrap()
            .success());
        let piped = transfer::upload(&id, &[pipe], &dir, overwrite, &[], &all);
        assert_eq!(piped.report.failed.len(), 1);
        assert_eq!(piped.report.failed[0].1, "not a file or folder");
    }

    std::fs::create_dir_all(served.join("clash/old")).unwrap();
    std::fs::write(served.join("clash/old/keep.txt"), "gone soon").unwrap();
    std::fs::write(local.join("clash"), "now a file").unwrap();
    let replaced_folder = transfer::upload(&id, &[local.join("clash")], &dir, overwrite, &[], &all);
    assert!(
        replaced_folder.report.failed.is_empty(),
        "{:?}",
        replaced_folder.report.failed
    );
    assert_eq!(
        std::fs::read_to_string(served.join("clash")).unwrap(),
        "now a file"
    );

    std::fs::write(served.join("swap"), "was a file").unwrap();
    std::fs::create_dir_all(local.join("swap/inner")).unwrap();
    std::fs::write(local.join("swap/inner/c.txt"), "charlie").unwrap();
    let replaced_file = transfer::upload(&id, &[local.join("swap")], &dir, overwrite, &[], &all);
    assert!(
        replaced_file.report.failed.is_empty(),
        "{:?}",
        replaced_file.report.failed
    );
    assert_eq!(
        std::fs::read_to_string(served.join("swap/inner/c.txt")).unwrap(),
        "charlie"
    );

    #[cfg(unix)]
    {
        std::fs::create_dir_all(served.join("stuck/ro")).unwrap();
        std::fs::write(served.join("stuck/ro/x.txt"), "x").unwrap();
        set_mode(&served.join("stuck/ro"), 0o555);
        std::fs::write(local.join("stuck"), "replacement").unwrap();
        let stuck = transfer::upload(&id, &[local.join("stuck")], &dir, overwrite, &[], &all);
        set_mode(&served.join("stuck/ro"), 0o755);
        assert_eq!(stuck.report.failed.len(), 1, "{:?}", stuck.report.failed);
        assert_eq!(stuck.report.failed[0].0, "stuck");
        assert!(stuck.report.failed[0]
            .1
            .contains("Failed to remove remote directory"));
        assert!(served.join("stuck").is_dir());

        let sealed = local.join("sealed");
        std::fs::create_dir_all(&sealed).unwrap();
        std::fs::write(sealed.join("inside.txt"), "x").unwrap();
        set_mode(&sealed, 0o000);
        let sealed_out = transfer::upload(
            &id,
            std::slice::from_ref(&sealed),
            &dir,
            overwrite,
            &[],
            &all,
        );
        set_mode(&sealed, 0o755);
        assert_eq!(
            sealed_out.report.failed.len(),
            1,
            "{:?}",
            sealed_out.report.failed
        );
        assert_eq!(sealed_out.report.failed[0].0, "sealed");
    }

    std::fs::write(served.join("ledger.txt"), "old").unwrap();
    std::fs::write(served.join("ledger.txt.oryn-old"), "parked").unwrap();
    std::fs::write(local.join("ledger.txt"), "new").unwrap();
    let parked = transfer::upload(&id, &[local.join("ledger.txt")], &dir, overwrite, &[], &all);
    assert_eq!(parked.report.failed.len(), 1, "{:?}", parked.report.failed);
    assert!(parked.landed.is_empty());
    assert_eq!(
        std::fs::read_to_string(served.join("ledger.txt")).unwrap(),
        "old"
    );
    assert!(!served.join(".ledger.txt.oryn-part").exists());

    std::fs::write(served.join("ballast.txt"), "keep me").unwrap();
    std::fs::write(local.join("ballast.txt"), vec![b'n'; 300_000]).unwrap();
    let vanishing = RemovePartOnFirstChunk {
        dir: served.clone(),
        name: "ballast.txt",
        removed: AtomicBool::new(false),
    };
    let ballast = transfer::upload(
        &id,
        &[local.join("ballast.txt")],
        &dir,
        overwrite,
        &[],
        &vanishing,
    );
    assert_eq!(
        ballast.report.failed.len(),
        1,
        "{:?}",
        ballast.report.failed
    );
    assert!(ballast.landed.is_empty());
    assert_eq!(
        std::fs::read_to_string(served.join("ballast.txt")).unwrap(),
        "keep me",
        "a failed replace puts the old server file back"
    );
    assert!(!served.join("ballast.txt.oryn-old").exists());

    std::fs::write(local.join("fresh.bin"), vec![b'f'; 200_000]).unwrap();
    let fresh_sink = RemovePartOnFirstChunk {
        dir: served.clone(),
        name: "fresh.bin",
        removed: AtomicBool::new(false),
    };
    let fresh = transfer::upload(
        &id,
        &[local.join("fresh.bin")],
        &dir,
        overwrite,
        &[],
        &fresh_sink,
    );
    assert_eq!(fresh.report.failed.len(), 1, "{:?}", fresh.report.failed);
    assert!(fresh.landed.is_empty());
    assert!(
        !served.join("fresh.bin").exists(),
        "a failed new upload leaves no file behind"
    );

    let wrap = local.join("wrap/inner");
    std::fs::create_dir_all(&wrap).unwrap();
    std::fs::write(wrap.join("x.txt"), "ex").unwrap();
    let dotted = local.join("wrap/inner/..");
    let named = transfer::upload(
        &id,
        std::slice::from_ref(&dotted),
        &dir,
        overwrite,
        &[(dotted.clone(), "from-dotdot".into())],
        &all,
    );
    assert!(named.report.failed.is_empty(), "{:?}", named.report.failed);
    assert_eq!(
        std::fs::read_to_string(served.join("from-dotdot/inner/x.txt")).unwrap(),
        "ex"
    );

    let cancel_tree = local.join("cancel-tree");
    std::fs::create_dir_all(&cancel_tree).unwrap();
    std::fs::write(cancel_tree.join("a.txt"), "first").unwrap();
    std::fs::write(cancel_tree.join("b.txt"), "second").unwrap();
    let stop_after_first = CancelAfterDone {
        done: AtomicUsize::new(0),
    };
    let stopped = transfer::upload(&id, &[cancel_tree], &dir, overwrite, &[], &stop_after_first);
    assert!(stopped.report.cancelled);
    assert!(stopped.landed.is_empty());
    assert_eq!(
        std::fs::read_to_string(served.join("cancel-tree/a.txt")).unwrap(),
        "first"
    );
    assert!(!served.join("cancel-tree/b.txt").exists());

    std::fs::write(local.join("vanish.txt"), "gone").unwrap();
    let vanish_sink = RemovePartOnFirstChunk {
        dir: served.clone(),
        name: "vanish.txt",
        removed: AtomicBool::new(false),
    };
    let skip = OverwritePolicy::Skip;
    let vanished = transfer::upload(
        &id,
        &[local.join("vanish.txt")],
        &dir,
        skip,
        &[],
        &vanish_sink,
    );
    assert_eq!(vanished.report.failed.len(), 1, "{:?}", vanished.report);
    assert!(!served.join("vanish.txt").exists());

    for policy in [OverwritePolicy::Skip, OverwritePolicy::KeepBoth] {
        std::fs::write(local.join("late.txt"), "upload").unwrap();
        let _ = std::fs::remove_file(served.join("late.txt"));
        let meanwhile = WriteOnFirstChunk {
            path: served.join("late.txt"),
            written: AtomicBool::new(false),
        };
        let late = transfer::upload(
            &id,
            &[local.join("late.txt")],
            &dir,
            policy,
            &[],
            &meanwhile,
        );
        assert_eq!(late.report.skipped, 1, "{policy:?}");
        assert!(late.landed.is_empty());
        assert_eq!(
            std::fs::read_to_string(served.join("late.txt")).unwrap(),
            "other program",
            "{policy:?} never replaces a file that appears during the upload"
        );
        assert!(!std::fs::read_dir(&served).unwrap().any(|e| e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .ends_with(".oryn-part")));
    }

    std::fs::write(served.join(".kept.txt.oryn-part"), "mine").unwrap();
    std::fs::write(local.join("kept.txt"), "sent").unwrap();
    let beside = transfer::upload(&id, &[local.join("kept.txt")], &dir, overwrite, &[], &all);
    assert_eq!(beside.report.done, 1, "{:?}", beside.report.failed);
    assert_eq!(
        std::fs::read_to_string(served.join("kept.txt")).unwrap(),
        "sent"
    );
    assert_eq!(
        std::fs::read_to_string(served.join(".kept.txt.oryn-part")).unwrap(),
        "mine"
    );

    mount::unmount(&id);
}

struct WriteOnFirstChunk {
    path: PathBuf,
    written: AtomicBool,
}

impl ProgressSink for WriteOnFirstChunk {
    fn emit(&self, payload: serde_json::Value) {
        if payload["type"] == "file" && !self.written.swap(true, Ordering::SeqCst) {
            std::fs::write(&self.path, "other program").unwrap();
        }
    }

    fn is_aborted(&self) -> bool {
        false
    }
}

struct RemovePartOnFirstChunk {
    dir: PathBuf,
    name: &'static str,
    removed: AtomicBool,
}

impl ProgressSink for RemovePartOnFirstChunk {
    fn emit(&self, payload: serde_json::Value) {
        if payload["type"] == "file" && !self.removed.swap(true, Ordering::SeqCst) {
            let head = format!(".{}.", self.name);
            let part = std::fs::read_dir(&self.dir)
                .unwrap()
                .map(|e| e.unwrap().path())
                .find(|p| {
                    let n = p.file_name().unwrap().to_string_lossy();
                    n.starts_with(&head) && n.ends_with(".oryn-part")
                })
                .unwrap();
            std::fs::remove_file(part).unwrap();
        }
    }

    fn is_aborted(&self) -> bool {
        false
    }
}

struct CancelAfterDone {
    done: AtomicUsize,
}

impl ProgressSink for CancelAfterDone {
    fn emit(&self, payload: serde_json::Value) {
        if payload["type"] == "done" {
            self.done.fetch_add(1, Ordering::SeqCst);
        }
    }

    fn is_aborted(&self) -> bool {
        self.done.load(Ordering::SeqCst) >= 1
    }
}
