#!/usr/bin/env bash
# Signs the checksum files of a release for the updater, and writes <file>.sig next to each.
# The private key comes in UPDATE_SIGNING_KEY. UPDATE_PUBLIC_KEY names the public key that has to
# accept the signatures, by default the one in the source. See docs/RELEASING.md.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
PUBLIC_KEY="${UPDATE_PUBLIC_KEY:-$ROOT/crates/oryn-core/src/update/release_key.pub}"

if [ -z "${UPDATE_SIGNING_KEY:-}" ]; then
  echo "UPDATE_SIGNING_KEY is not set, so installed copies of Oryn would refuse this release" >&2
  exit 1
fi
if [ $# -eq 0 ]; then
  echo "usage: $0 <checksum file>..." >&2
  exit 2
fi

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
(umask 077 && printf '%s\n' "$UPDATE_SIGNING_KEY" > "$WORK/key.pem")

for file in "$@"; do
  openssl pkeyutl -sign -rawin -inkey "$WORK/key.pem" -in "$file" -out "$WORK/signature"
  # Fails when the secret does not belong to the key that installed copies carry.
  openssl pkeyutl -verify -rawin -pubin -inkey "$PUBLIC_KEY" -in "$file" -sigfile "$WORK/signature"
  base64 < "$WORK/signature" | tr -d '\n' > "$file.sig"
done
