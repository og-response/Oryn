use anyhow::{bail, Context, Result};
use aws_lc_rs::signature::{UnparsedPublicKey, VerificationAlgorithm, ED25519, ML_DSA_65};
use base64::{engine::general_purpose::STANDARD, Engine};
use oryn_words::tr;

pub const RELEASE_KEYS: ReleaseKeys = ReleaseKeys {
    ed25519: include_str!("release_key.pub"),
    ml_dsa_65: include_str!("release_key_ml_dsa_65.pub"),
};

const ED25519_PREFIX: [u8; 12] = [
    0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00,
];
const ML_DSA_65_PREFIX: [u8; 22] = [
    0x30, 0x82, 0x07, 0xb2, 0x30, 0x0b, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x03,
    0x12, 0x03, 0x82, 0x07, 0xa1, 0x00,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheme {
    Ed25519,
    MlDsa65,
}

impl Scheme {
    pub fn signature_of(self, checksums: &str) -> String {
        match self {
            Self::Ed25519 => format!("{checksums}.sig"),
            Self::MlDsa65 => format!("{checksums}.ml-dsa-65.sig"),
        }
    }

    fn prefix(self) -> &'static [u8] {
        match self {
            Self::Ed25519 => &ED25519_PREFIX,
            Self::MlDsa65 => &ML_DSA_65_PREFIX,
        }
    }

    fn key_length(self) -> usize {
        match self {
            Self::Ed25519 => 32,
            Self::MlDsa65 => 1952,
        }
    }

    fn algorithm(self) -> &'static dyn VerificationAlgorithm {
        match self {
            Self::Ed25519 => &ED25519,
            Self::MlDsa65 => &ML_DSA_65,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReleaseKeys {
    pub ed25519: &'static str,
    pub ml_dsa_65: &'static str,
}

impl ReleaseKeys {
    pub fn parse(&self) -> Result<[ReleaseKey; 2]> {
        Ok([
            ReleaseKey::from_pem(Scheme::Ed25519, self.ed25519)?,
            ReleaseKey::from_pem(Scheme::MlDsa65, self.ml_dsa_65)?,
        ])
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseKey {
    scheme: Scheme,
    bytes: Vec<u8>,
}

impl ReleaseKey {
    pub fn from_pem(scheme: Scheme, pem: &str) -> Result<Self> {
        let body: String = pem
            .lines()
            .map(str::trim)
            .filter(|line| !line.starts_with("-----"))
            .collect();
        let bytes = STANDARD
            .decode(body)
            .ok()
            .and_then(|der| Some(der.strip_prefix(scheme.prefix())?.to_vec()))
            .filter(|bytes| bytes.len() == scheme.key_length())
            .context(tr!(
                "This copy of Oryn has no release key, so it can't check updates."
            ))?;
        Ok(Self { scheme, bytes })
    }

    pub fn scheme(&self) -> Scheme {
        self.scheme
    }

    pub fn verify(&self, message: &str, signature: &str) -> Result<()> {
        let valid = STANDARD.decode(signature.trim()).is_ok_and(|signature| {
            UnparsedPublicKey::new(self.scheme.algorithm(), &self.bytes)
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

#[cfg(test)]
pub(super) const TEST_KEYS: ReleaseKeys = ReleaseKeys {
    ed25519: "-----BEGIN PUBLIC KEY-----
MCowBQYDK2VwAyEAdQgQ0aj1DhQERFRrdBtkAsoV2jUW4/63qW9ackbEd68=
-----END PUBLIC KEY-----
",
    ml_dsa_65: include_str!("../../tests/update/ml_dsa_65.pub"),
};

#[cfg(test)]
mod tests {
    use super::*;

    const SUMS: &str = "11507a0e2f5e69d5dfa40a62a1bd7b6ee57e6bcd85c67c9b8431b36fff21c437  Oryn_1.0.0_x64_portable.exe\n";
    const ED25519_SIGNATURE: &str =
        "jJWizcRFBYjO40yIQglczwe1uBqwtcTao5YOKGgN9bHUALR1RKIfnRD1B2V6nTB9AOUhB56Hw9oyJTtj4ntsBw==";
    const OTHER_ED25519_SIGNATURE: &str =
        "z8JVR4TLhqPbqqAynSId7EuQVeT6LGtK+2J2w3VGrWdemoyLNKyOKCrBwhTGzhx2efQFn0OnTPCMsHlFUTqKDA==";
    const ML_DSA_65_SIGNATURE: &str = include_str!("../../tests/update/core.ml_dsa_65");
    const OTHER_ML_DSA_65_SIGNATURE: &str = include_str!("../../tests/update/foreign.ml_dsa_65");

    const SIGNATURES: [&str; 2] = [ED25519_SIGNATURE, ML_DSA_65_SIGNATURE];
    const FOREIGN: [&str; 2] = [OTHER_ED25519_SIGNATURE, OTHER_ML_DSA_65_SIGNATURE];

    #[test]
    fn the_bundled_release_keys_are_real_keys() {
        assert!(
            RELEASE_KEYS.parse().is_ok(),
            "run scripts/new-update-key.sh and commit the public key, see docs/RELEASING.md"
        );
        assert_ne!(RELEASE_KEYS.ed25519.trim(), TEST_KEYS.ed25519.trim());
        assert_ne!(RELEASE_KEYS.ml_dsa_65.trim(), TEST_KEYS.ml_dsa_65.trim());
    }

    #[test]
    fn signatures_made_with_openssl_are_accepted() {
        for (key, signature) in TEST_KEYS.parse().unwrap().iter().zip(SIGNATURES) {
            assert!(key.verify(SUMS, signature).is_ok());
            assert!(key.verify(SUMS, &format!("{signature}\r\n")).is_ok());
        }
    }

    #[test]
    fn a_key_with_windows_line_ends_is_the_same_key() {
        for (scheme, pem) in [
            (Scheme::Ed25519, TEST_KEYS.ed25519),
            (Scheme::MlDsa65, TEST_KEYS.ml_dsa_65),
        ] {
            let pem = pem.replace("\r\n", "\n");
            assert_eq!(
                ReleaseKey::from_pem(scheme, &pem.replace('\n', "\r\n")).unwrap(),
                ReleaseKey::from_pem(scheme, &pem).unwrap()
            );
        }
    }

    #[test]
    fn a_changed_text_a_foreign_key_and_junk_are_refused() {
        let keys = TEST_KEYS.parse().unwrap();
        for ((key, signature), foreign) in keys.iter().zip(SIGNATURES).zip(FOREIGN) {
            assert!(key
                .verify(&SUMS.replace("1.0.0", "1.0.1"), signature)
                .is_err());
            assert!(key.verify(SUMS, foreign).is_err());
            for junk in ["", "not base64!", "AAAA", &signature[4..]] {
                assert!(key.verify(SUMS, junk).is_err(), "{junk}");
            }
        }
    }

    #[test]
    fn a_signature_of_one_scheme_does_not_pass_for_the_other() {
        let [ed25519, ml_dsa_65] = TEST_KEYS.parse().unwrap();
        assert!(ed25519.verify(SUMS, ML_DSA_65_SIGNATURE).is_err());
        assert!(ml_dsa_65.verify(SUMS, ED25519_SIGNATURE).is_err());
    }

    #[test]
    fn a_file_without_the_right_key_gives_no_key() {
        for scheme in [Scheme::Ed25519, Scheme::MlDsa65] {
            for text in ["", "There is no release key yet.", "AAAA"] {
                assert!(ReleaseKey::from_pem(scheme, text).is_err(), "{text}");
            }
        }
        assert!(ReleaseKey::from_pem(Scheme::Ed25519, TEST_KEYS.ml_dsa_65).is_err());
        assert!(ReleaseKey::from_pem(Scheme::MlDsa65, TEST_KEYS.ed25519).is_err());
        let mut lines: Vec<&str> = TEST_KEYS.ml_dsa_65.lines().collect();
        lines.remove(2);
        assert!(ReleaseKey::from_pem(Scheme::MlDsa65, &lines.join("\n")).is_err());
    }
}
