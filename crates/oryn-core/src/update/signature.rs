use anyhow::{bail, Context, Result};
use aws_lc_rs::signature::{UnparsedPublicKey, ED25519};
use base64::{engine::general_purpose::STANDARD, Engine};
use oryn_words::tr;

/// The public half of the key that signs the checksums of a release. The private half is
/// only in the `UPDATE_SIGNING_KEY` secret of the repository. See docs/RELEASING.md.
pub const RELEASE_KEY: &str = include_str!("release_key.pub");

/// What a PEM file puts before the 32 bytes of an Ed25519 public key.
const PEM_PREFIX: [u8; 12] = [
    0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00,
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseKey([u8; 32]);

impl ReleaseKey {
    pub fn from_pem(pem: &str) -> Result<Self> {
        let body: String = pem
            .lines()
            .map(str::trim)
            .filter(|line| !line.starts_with("-----"))
            .collect();
        let key = STANDARD
            .decode(body)
            .ok()
            .and_then(|der| der.strip_prefix(&PEM_PREFIX)?.try_into().ok())
            .context(tr!(
                "This copy of Oryn has no release key, so it can't check updates."
            ))?;
        Ok(Self(key))
    }

    /// `signature` is the Base64 text of the `.sig` file next to the checksums.
    pub fn verify(&self, message: &str, signature: &str) -> Result<()> {
        let valid = STANDARD.decode(signature.trim()).is_ok_and(|signature| {
            UnparsedPublicKey::new(&ED25519, &self.0)
                .verify(message.as_bytes(), &signature)
                .is_ok()
        });
        if !valid {
            bail!(tr!(
                "The signature of this release is wrong, so Oryn won't install it."
            ));
        }
        Ok(())
    }
}

/// A throwaway key made for the tests with OpenSSL, as the release workflow does.
#[cfg(test)]
pub(super) const TEST_KEY: &str = "-----BEGIN PUBLIC KEY-----
MCowBQYDK2VwAyEAdQgQ0aj1DhQERFRrdBtkAsoV2jUW4/63qW9ackbEd68=
-----END PUBLIC KEY-----
";

#[cfg(test)]
mod tests {
    use super::*;

    const SUMS: &str = "11507a0e2f5e69d5dfa40a62a1bd7b6ee57e6bcd85c67c9b8431b36fff21c437  Oryn_1.0.0_x64_portable.exe\n";
    const SIGNATURE: &str =
        "jJWizcRFBYjO40yIQglczwe1uBqwtcTao5YOKGgN9bHUALR1RKIfnRD1B2V6nTB9AOUhB56Hw9oyJTtj4ntsBw==";
    const OTHER_KEY_SIGNATURE: &str =
        "z8JVR4TLhqPbqqAynSId7EuQVeT6LGtK+2J2w3VGrWdemoyLNKyOKCrBwhTGzhx2efQFn0OnTPCMsHlFUTqKDA==";

    #[test]
    fn the_bundled_release_key_is_a_real_key() {
        assert!(
            ReleaseKey::from_pem(RELEASE_KEY).is_ok(),
            "run scripts/new-update-key.sh and commit release_key.pub"
        );
        assert_ne!(RELEASE_KEY.trim(), TEST_KEY.trim());
    }

    #[test]
    fn a_signature_made_with_openssl_is_accepted() {
        let key = ReleaseKey::from_pem(TEST_KEY).unwrap();
        assert!(key.verify(SUMS, SIGNATURE).is_ok());
        assert!(key.verify(SUMS, &format!("{SIGNATURE}\r\n")).is_ok());
        let windows = ReleaseKey::from_pem(&TEST_KEY.replace('\n', "\r\n")).unwrap();
        assert_eq!(windows, key);
    }

    #[test]
    fn a_changed_text_a_foreign_key_and_junk_are_refused() {
        let key = ReleaseKey::from_pem(TEST_KEY).unwrap();
        assert!(key
            .verify(&SUMS.replace("1.0.0", "1.0.1"), SIGNATURE)
            .is_err());
        assert!(key.verify(SUMS, OTHER_KEY_SIGNATURE).is_err());
        for junk in ["", "not base64!", "AAAA", &SIGNATURE[4..]] {
            assert!(key.verify(SUMS, junk).is_err(), "{junk}");
        }
    }

    #[test]
    fn a_file_without_an_ed25519_key_gives_no_key() {
        for text in ["", "There is no release key yet.", "AAAA"] {
            assert!(ReleaseKey::from_pem(text).is_err(), "{text}");
        }
    }
}
