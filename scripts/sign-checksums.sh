#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
KEYS="$ROOT/crates/oryn-core/src/update"

if [ $# -eq 0 ]; then
  echo "usage: $0 <checksum file>..." >&2
  exit 2
fi

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

take_key() {
  local secret="$1" scheme="$2"
  if [ -z "${!secret:-}" ]; then
    echo "$secret is not set, so installed copies of Oryn would refuse this release" >&2
    exit 1
  fi
  (umask 077 && printf '%s\n' "${!secret}" > "$WORK/$scheme.pem")
}

sign() {
  local scheme="$1" public_key="$2" file="$3" suffix="$4"
  openssl pkeyutl -sign -rawin -inkey "$WORK/$scheme.pem" -in "$file" -out "$WORK/signature"
  openssl pkeyutl -verify -rawin -pubin -inkey "$public_key" -in "$file" -sigfile "$WORK/signature"
  base64 < "$WORK/signature" | tr -d '\n' > "$file.$suffix"
}

take_key UPDATE_SIGNING_KEY ed25519
take_key UPDATE_SIGNING_KEY_ML_DSA_65 ml-dsa-65

for file in "$@"; do
  sign ed25519 "${UPDATE_PUBLIC_KEY:-$KEYS/release_key.pub}" "$file" sig
  sign ml-dsa-65 "${UPDATE_PUBLIC_KEY_ML_DSA_65:-$KEYS/release_key_ml_dsa_65.pub}" "$file" ml-dsa-65.sig
done
