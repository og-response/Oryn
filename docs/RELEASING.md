# Releasing

Push a `v*` tag that matches the version in `Cargo.toml`. The Release workflow builds every package, signs the checksums and publishes the release.

Before it builds anything, it runs the whole of the Rust app workflow on the tagged commit: lint, tests, packaging and `cargo deny` with `deny.toml`. When one of them fails, nothing is signed or published.

The parsers of files from strangers are fuzzed once a week by the Fuzz workflow. To run one yourself on Linux: `cargo +nightly fuzz run archive` (also `office`, `pdf`, `text`).

## How an update is trusted

1. Oryn asks GitHub for the latest release by the number of the repository. The number stays the same when the account or the repository is renamed.
2. Each `SHA256SUMS-<system>.txt` has a `.sig` file, an Ed25519 signature made by `scripts/sign-checksums.sh`. Oryn checks it with the public key in `crates/oryn-core/src/update/release_key.pub`.
3. The download must match its checksum. The version is part of the file name in the signed list, so an old program can't be offered as a new one.

If any step fails, Oryn stays as it is.

## The key

Run this once, and commit `release_key.pub`:

```bash
scripts/new-update-key.sh ~/oryn-update-key.pem
```

It stores the private key in the `UPDATE_SIGNING_KEY` secret and in the file you name. Keep that file in a password manager. Without a key the tests fail, and Oryn refuses every update.

## Replacing the key

An installed copy accepts only the key it carries. So the Release workflow checks its own signatures with the key of the last published release, and stops when they don't match.

**If the key leaked and you still have it**, one release hands over from the old key to the new one:

1. Make the new key and commit `release_key.pub`. The secret keeps the old key.

   ```bash
   scripts/new-update-key.sh --replace ~/oryn-update-key-2.pem
   ```

2. Release as usual. This release carries the new key and is signed with the old one, so installed copies accept it.
3. When it is published, put the new key in the secret. If you forget, the next release stops before it is published.

   ```bash
   gh secret set UPDATE_SIGNING_KEY --repo og-response/Oryn < ~/oryn-update-key-2.pem
   ```

A copy that was not updated to that release refuses all later ones. Its owner has to download Oryn by hand.

**If the key is lost**, no installed copy can accept the next release, and everyone has to download it by hand. Do step 1 and step 3 right away. Then start the Release workflow by hand with `old_key_lost` and `publish` on.
