# Releasing

Push a `v*` tag that matches the version in `Cargo.toml`. The Release workflow builds every package, signs the checksums and publishes the release.

Before it builds anything, it runs the whole of the Rust app workflow on the tagged commit: lint, tests, packaging and `cargo deny` with `deny.toml`. When one of them fails, nothing is signed or published.

The parsers of files from strangers are fuzzed once a week by the Fuzz workflow. To run one yourself on Linux: `cargo +nightly fuzz run archive` (also `office`, `pdf`, `text`).

## How an update is trusted

1. Oryn asks GitHub for the latest release by the number of the repository. The number stays the same when the account or the repository is renamed.
2. Each `SHA256SUMS-<system>.txt` has two signatures, made by `scripts/sign-checksums.sh`. Oryn requires both and checks them with the public keys it carries, in `crates/oryn-core/src/update`:

   | | Signature | Public key | Secret |
   | --- | --- | --- | --- |
   | Ed25519 | `SHA256SUMS-<system>.txt.sig` | `release_key.pub` | `UPDATE_SIGNING_KEY` |
   | ML-DSA-65 | `SHA256SUMS-<system>.txt.ml-dsa-65.sig` | `release_key_ml_dsa_65.pub` | `UPDATE_SIGNING_KEY_ML_DSA_65` |

   ML-DSA-65 is there for the day when a quantum computer can forge Ed25519. Ed25519 is there because ML-DSA and its code are young.
3. The download must match its checksum. The version is part of the file name in the signed list, so an old program can't be offered as a new one.

If any step fails, Oryn stays as it is.

Versions 0.1.2 to 0.2.0 know only the Ed25519 signature, and older ones only the checksums. They update as before, as long as the names of these files and the Ed25519 key stay the same.

## The keys

Run this once for each key, and commit the public key that it writes:

```bash
scripts/new-update-key.sh ed25519 ~/oryn-update-key.pem
scripts/new-update-key.sh ml-dsa-65 ~/oryn-update-key-ml-dsa-65.pem
```

It needs the GitHub CLI, signed in, and for ML-DSA-65 OpenSSL 3.5 or newer (on macOS `brew install openssl@3`). It stores the private key in the secret and in the file you name. Keep both files in a password manager. Without both keys the tests fail, and Oryn refuses every update.

## Replacing a key

An installed copy accepts only the keys it carries. So the Release workflow checks its own signatures with the keys of the last published release, and stops when they don't match. A key that the last release did not carry yet is checked with the one in the source.

The steps are the same for both keys. These are for Ed25519; for the other, use `ml-dsa-65` and `UPDATE_SIGNING_KEY_ML_DSA_65`.

**If a key leaked and you still have it**, one release hands over from the old key to the new one:

1. Make the new key and commit the public key. The secret keeps the old key.

   ```bash
   scripts/new-update-key.sh --replace ed25519 ~/oryn-update-key-2.pem
   ```

2. Release as usual. This release carries the new key and is signed with the old one, so installed copies accept it.
3. When it is published, put the new key in the secret. If you forget, the next release stops before it is published.

   ```bash
   gh secret set UPDATE_SIGNING_KEY --repo og-response/Oryn < ~/oryn-update-key-2.pem
   ```

A copy that was not updated to that release refuses all later ones. Its owner has to download Oryn by hand.

**If a key is lost**, even one of the two, no installed copy that carries it can accept the next release, and everyone has to download it by hand. Do step 1 and step 3 right away. Then start the Release workflow by hand with `old_key_lost` and `publish` on.
