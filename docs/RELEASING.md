# Releasing

Push a `v*` tag that matches the version in `Cargo.toml`. The Release workflow builds every package, signs the checksums and publishes the release.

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

**If the key is lost or leaked**, installed copies accept only the old key. Make a new one (empty `release_key.pub` first). If the old key is lost, people have to download the next version by hand. If you still have it, sign one more release with it that already carries the new public key, and use the new one after that.
