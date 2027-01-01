use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use oryn_words::tr;

use super::checksums::Checksums;
use super::release::Release;
use super::signature::ReleaseKeys;
use super::target::Target;

pub trait Fetch: Send + Sync {
    fn text(&self, url: &str) -> Result<String>;
    fn save(&self, url: &str, dest: &Path) -> Result<()>;
}

pub struct Updater<F: Fetch> {
    fetch: F,
    work: PathBuf,
    keys: ReleaseKeys,
}

impl<F: Fetch> Updater<F> {
    pub fn new(fetch: F, work: PathBuf, keys: ReleaseKeys) -> Self {
        Self { fetch, work, keys }
    }

    pub fn install(&self, release: &Release, target: &Target) -> Result<PathBuf> {
        let _ = fs::remove_dir_all(&self.work);
        fs::create_dir_all(&self.work)?;
        let result = self.run(release, target);
        let _ = fs::remove_dir_all(&self.work);
        result
    }

    fn run(&self, release: &Release, target: &Target) -> Result<PathBuf> {
        let asset = release
            .asset(&target.asset)
            .context(tr!("This release has no download for your system yet."))?;
        let sums = release.asset(&target.checksums).context(tr!(
            "This release has no checksums, so Oryn can't check the download."
        ))?;
        let keys = self.keys.parse()?;
        let mut signatures = Vec::with_capacity(keys.len());
        for key in &keys {
            let signature = release
                .asset(&key.scheme().signature_of(&target.checksums))
                .context(tr!("This release isn't signed, so Oryn won't install it."))?;
            signatures.push((key, signature));
        }
        let sums = self
            .fetch
            .text(&sums.url)
            .context(tr!("Oryn couldn't download the checksums."))?;
        for (key, signature) in signatures {
            let signature = self
                .fetch
                .text(&signature.url)
                .context(tr!("Oryn couldn't download the signature."))?;
            key.verify(&sums, &signature)?;
        }
        let checksums = Checksums::parse(&sums);
        let file = self.work.join(&asset.name);
        self.fetch
            .save(&asset.url, &file)
            .context(tr!("Oryn couldn't download the update."))?;
        checksums.verify(&asset.name, &file)?;
        target.installer().install(&file, &self.work)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::update::release::Asset;
    use crate::update::signature::{ReleaseKeys, TEST_KEYS};
    use crate::update::target::Method;
    use std::collections::HashMap;

    const SUMS: &str = "11507a0e2f5e69d5dfa40a62a1bd7b6ee57e6bcd85c67c9b8431b36fff21c437  Oryn_1.0.0_x64_portable.exe\n";
    const SIGNATURE: &str =
        "jJWizcRFBYjO40yIQglczwe1uBqwtcTao5YOKGgN9bHUALR1RKIfnRD1B2V6nTB9AOUhB56Hw9oyJTtj4ntsBw==";
    const ML_DSA_65_SIGNATURE: &str = include_str!("../../tests/update/core.ml_dsa_65");
    const OTHER_ML_DSA_65_SIGNATURE: &str = include_str!("../../tests/update/foreign.ml_dsa_65");

    struct Canned(HashMap<&'static str, Vec<u8>>);

    impl Fetch for Canned {
        fn text(&self, url: &str) -> Result<String> {
            Ok(String::from_utf8(self.0.get(url).context("404")?.clone())?)
        }

        fn save(&self, url: &str, dest: &Path) -> Result<()> {
            fs::write(dest, self.0.get(url).context("404")?)?;
            Ok(())
        }
    }

    fn release() -> Release {
        let asset = |name: &str, url: &str| Asset {
            name: name.into(),
            url: url.into(),
        };
        Release {
            version: "1.0.0".into(),
            url: "page".into(),
            assets: vec![
                asset("Oryn_1.0.0_x64_portable.exe", "exe"),
                asset("SHA256SUMS-windows.txt", "sums"),
                asset("SHA256SUMS-windows.txt.sig", "sig"),
                asset("SHA256SUMS-windows.txt.ml-dsa-65.sig", "sig2"),
            ],
        }
    }

    fn target(exe: &Path) -> Target {
        Target {
            asset: "Oryn_1.0.0_x64_portable.exe".into(),
            checksums: "SHA256SUMS-windows.txt".into(),
            method: Method::Binary {
                exe: exe.to_path_buf(),
            },
        }
    }

    fn attempt(
        release: &Release,
        target_version: &str,
        keys: ReleaseKeys,
        files: [(&'static str, &[u8]); 4],
    ) -> (Option<String>, Vec<u8>) {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("Oryn.exe");
        fs::write(&exe, b"old").unwrap();
        let work = dir.path().join("work");
        let fetch = Canned(files.map(|(url, body)| (url, body.to_vec())).into());
        let mut target = target(&exe);
        target.asset = format!("Oryn_{target_version}_x64_portable.exe");
        let result = Updater::new(fetch, work.clone(), keys).install(release, &target);
        assert!(!work.exists());
        let error = match result {
            Ok(back) => {
                assert_eq!(back, exe);
                None
            }
            Err(err) => Some(err.to_string()),
        };
        (error, fs::read(&exe).unwrap())
    }

    fn files(exe: &'static [u8]) -> [(&'static str, &'static [u8]); 4] {
        [
            ("exe", exe),
            ("sums", SUMS.as_bytes()),
            ("sig", SIGNATURE.as_bytes()),
            ("sig2", ML_DSA_65_SIGNATURE.as_bytes()),
        ]
    }

    fn assert_refused((error, program): (Option<String>, Vec<u8>), reason: &str) {
        let error = error.expect("the update should be refused");
        assert!(error.contains(reason), "{error}");
        assert_eq!(program, b"old");
    }

    #[test]
    fn installs_a_signed_download_and_cleans_up() {
        let (error, program) = attempt(&release(), "1.0.0", TEST_KEYS, files(b"new"));
        assert_eq!(error, None);
        assert_eq!(program, b"new");
    }

    #[test]
    fn refuses_a_download_that_fails_its_checksum() {
        let result = attempt(&release(), "1.0.0", TEST_KEYS, files(b"tampered"));
        assert_refused(result, "damaged");
    }

    #[test]
    fn refuses_checksums_that_were_changed_to_fit_another_program() {
        let forged = "0b0f14b7903fc8aee2b89330ad6c7384a3ae2e96f445085268ce5f8e0d33d549  Oryn_1.0.0_x64_portable.exe\n";
        let files = [
            ("exe", b"new oryn".as_slice()),
            ("sums", forged.as_bytes()),
            ("sig", SIGNATURE.as_bytes()),
            ("sig2", ML_DSA_65_SIGNATURE.as_bytes()),
        ];
        let result = attempt(&release(), "1.0.0", TEST_KEYS, files);
        assert_refused(result, "signature of this release is wrong");
    }

    #[test]
    fn refuses_an_old_signed_program_offered_as_a_newer_version() {
        let mut release = release();
        release.version = "1.0.1".into();
        release.assets[0].name = "Oryn_1.0.1_x64_portable.exe".into();
        let result = attempt(&release, "1.0.1", TEST_KEYS, files(b"new"));
        assert_refused(result, "no checksum for Oryn_1.0.1");
    }

    #[test]
    fn refuses_a_release_without_checksums_or_without_one_of_the_signatures() {
        for (missing, reason) in [
            ("SHA256SUMS-windows.txt", "no checksums"),
            ("SHA256SUMS-windows.txt.sig", "isn't signed"),
            ("SHA256SUMS-windows.txt.ml-dsa-65.sig", "isn't signed"),
        ] {
            let mut release = release();
            release.assets.retain(|asset| asset.name != missing);
            let result = attempt(&release, "1.0.0", TEST_KEYS, files(b"new"));
            assert_refused(result, reason);
        }
    }

    #[test]
    fn refuses_a_release_when_only_one_signature_is_right() {
        for (wrong, signature) in [(2, ML_DSA_65_SIGNATURE), (3, OTHER_ML_DSA_65_SIGNATURE)] {
            let mut files = files(b"new");
            files[wrong].1 = signature.as_bytes();
            let result = attempt(&release(), "1.0.0", TEST_KEYS, files);
            assert_refused(result, "signature of this release is wrong");
        }
    }

    #[test]
    fn refuses_every_release_when_oryn_lacks_one_of_the_keys() {
        for keys in [
            ReleaseKeys {
                ed25519: "no key yet",
                ..TEST_KEYS
            },
            ReleaseKeys {
                ml_dsa_65: "no key yet",
                ..TEST_KEYS
            },
        ] {
            let result = attempt(&release(), "1.0.0", keys, files(b"new"));
            assert_refused(result, "no release key");
        }
    }
}
