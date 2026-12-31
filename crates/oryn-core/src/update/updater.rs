use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use oryn_words::tr;

use super::checksums::Checksums;
use super::release::Release;
use super::signature::ReleaseKey;
use super::target::Target;

pub trait Fetch: Send + Sync {
    fn text(&self, url: &str) -> Result<String>;
    fn save(&self, url: &str, dest: &Path) -> Result<()>;
}

pub struct Updater<F: Fetch> {
    fetch: F,
    work: PathBuf,
    key: String,
}

impl<F: Fetch> Updater<F> {
    /// `key` is the PEM text of the public key that the release must be signed with.
    pub fn new(fetch: F, work: PathBuf, key: &str) -> Self {
        Self {
            fetch,
            work,
            key: key.into(),
        }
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
        let signature = release
            .asset(&format!("{}.sig", target.checksums))
            .context(tr!("This release isn't signed, so Oryn won't install it."))?;
        let key = ReleaseKey::from_pem(&self.key)?;
        let sums = self
            .fetch
            .text(&sums.url)
            .context(tr!("Oryn couldn't download the checksums."))?;
        let signature = self
            .fetch
            .text(&signature.url)
            .context(tr!("Oryn couldn't download the signature."))?;
        key.verify(&sums, &signature)?;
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
    use crate::update::signature::TEST_KEY;
    use crate::update::target::Method;
    use std::collections::HashMap;

    /// The checksum of `new`, signed with the test key.
    const SUMS: &str = "11507a0e2f5e69d5dfa40a62a1bd7b6ee57e6bcd85c67c9b8431b36fff21c437  Oryn_1.0.0_x64_portable.exe\n";
    const SIGNATURE: &str =
        "jJWizcRFBYjO40yIQglczwe1uBqwtcTao5YOKGgN9bHUALR1RKIfnRD1B2V6nTB9AOUhB56Hw9oyJTtj4ntsBw==";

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

    /// Tries the update on a program that holds `old`, and gives the error and what it holds after.
    fn attempt(
        release: &Release,
        target_version: &str,
        key: &str,
        files: [(&'static str, &[u8]); 3],
    ) -> (Option<String>, Vec<u8>) {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("Oryn.exe");
        fs::write(&exe, b"old").unwrap();
        let work = dir.path().join("work");
        let fetch = Canned(files.map(|(url, body)| (url, body.to_vec())).into());
        let mut target = target(&exe);
        target.asset = format!("Oryn_{target_version}_x64_portable.exe");
        let result = Updater::new(fetch, work.clone(), key).install(release, &target);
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

    fn files(exe: &'static [u8]) -> [(&'static str, &'static [u8]); 3] {
        [
            ("exe", exe),
            ("sums", SUMS.as_bytes()),
            ("sig", SIGNATURE.as_bytes()),
        ]
    }

    fn assert_refused((error, program): (Option<String>, Vec<u8>), reason: &str) {
        let error = error.expect("the update should be refused");
        assert!(error.contains(reason), "{error}");
        assert_eq!(program, b"old");
    }

    #[test]
    fn installs_a_signed_download_and_cleans_up() {
        let (error, program) = attempt(&release(), "1.0.0", TEST_KEY, files(b"new"));
        assert_eq!(error, None);
        assert_eq!(program, b"new");
    }

    #[test]
    fn refuses_a_download_that_fails_its_checksum() {
        let result = attempt(&release(), "1.0.0", TEST_KEY, files(b"tampered"));
        assert_refused(result, "damaged");
    }

    #[test]
    fn refuses_checksums_that_were_changed_to_fit_another_program() {
        let forged = "0b0f14b7903fc8aee2b89330ad6c7384a3ae2e96f445085268ce5f8e0d33d549  Oryn_1.0.0_x64_portable.exe\n";
        let files = [
            ("exe", b"new oryn".as_slice()),
            ("sums", forged.as_bytes()),
            ("sig", SIGNATURE.as_bytes()),
        ];
        let result = attempt(&release(), "1.0.0", TEST_KEY, files);
        assert_refused(result, "signature of this release is wrong");
    }

    #[test]
    fn refuses_an_old_signed_program_offered_as_a_newer_version() {
        let mut release = release();
        release.version = "1.0.1".into();
        release.assets[0].name = "Oryn_1.0.1_x64_portable.exe".into();
        let result = attempt(&release, "1.0.1", TEST_KEY, files(b"new"));
        assert_refused(result, "no checksum for Oryn_1.0.1");
    }

    #[test]
    fn refuses_a_release_without_checksums_or_without_a_signature() {
        let mut unsigned = release();
        unsigned.assets.pop();
        let result = attempt(&unsigned, "1.0.0", TEST_KEY, files(b"new"));
        assert_refused(result, "isn't signed");
        unsigned.assets.pop();
        let result = attempt(&unsigned, "1.0.0", TEST_KEY, files(b"new"));
        assert_refused(result, "no checksums");
    }

    #[test]
    fn refuses_every_release_when_oryn_has_no_key() {
        let result = attempt(&release(), "1.0.0", "no key yet", files(b"new"));
        assert_refused(result, "no release key");
    }
}
