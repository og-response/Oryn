#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
KEYS="$ROOT/crates/oryn-core/src/update"
REPO="og-response/Oryn"
USAGE="usage: $0 [--replace] <ed25519|ml-dsa-65> <file outside the repository for the private key>"

REPLACE=false
if [ "${1:-}" = "--replace" ]; then
  REPLACE=true
  shift
fi
if [ $# -ne 2 ]; then
  echo "$USAGE" >&2
  exit 2
fi
case "$1" in
  ed25519) ALGORITHM=ED25519 SECRET=UPDATE_SIGNING_KEY PUBLIC_KEY="$KEYS/release_key.pub" ;;
  ml-dsa-65) ALGORITHM=ML-DSA-65 SECRET=UPDATE_SIGNING_KEY_ML_DSA_65 PUBLIC_KEY="$KEYS/release_key_ml_dsa_65.pub" ;;
  *) echo "$USAGE" >&2; exit 2 ;;
esac
KEY="$2"

case "$(cd "$(dirname "$KEY")" && pwd -P)/" in
  "$(cd "$ROOT" && pwd -P)"/*) echo "Keep the private key outside the repository." >&2; exit 1 ;;
esac
if [ -e "$KEY" ]; then
  echo "$KEY already exists. Nothing was changed." >&2
  exit 1
fi
if ! $REPLACE && grep -q "BEGIN PUBLIC KEY" "$PUBLIC_KEY"; then
  echo "Oryn already has this release key. Installed copies refuse updates signed with another one." >&2
  echo "To replace it, follow docs/RELEASING.md." >&2
  exit 1
fi

OPENSSL=""
for candidate in openssl /opt/homebrew/opt/openssl@3/bin/openssl /usr/local/opt/openssl@3/bin/openssl; do
  if "$candidate" genpkey -algorithm "$ALGORITHM" -out /dev/null 2>/dev/null; then
    OPENSSL="$candidate"
    break
  fi
done
if [ -z "$OPENSSL" ]; then
  echo "This needs OpenSSL 3.5 or newer. On macOS: brew install openssl@3" >&2
  exit 1
fi

(umask 077 && "$OPENSSL" genpkey -algorithm "$ALGORITHM" -out "$KEY")
if ! $REPLACE && ! gh secret set "$SECRET" --repo "$REPO" < "$KEY"; then
  rm -f "$KEY"
  echo "GitHub did not take the secret. Nothing was changed. Sign in with: gh auth login" >&2
  exit 1
fi
"$OPENSSL" pkey -in "$KEY" -pubout -out "$PUBLIC_KEY"

echo "Done. Commit $PUBLIC_KEY."
if $REPLACE; then
  echo "The $SECRET secret still holds the old key. docs/RELEASING.md says when to change it."
fi
echo "Move $KEY to your password manager: GitHub never shows the secret again."
