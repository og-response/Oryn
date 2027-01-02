#!/usr/bin/env bash
# Makes the key that signs updates: the public half goes into the source, the private half into
# the UPDATE_SIGNING_KEY secret of the protected release environment and into the file you name.
#
#   scripts/new-update-key.sh ~/oryn-update-key.pem
#
# With --replace it makes a new key for a project that already has one, and leaves the secret
# alone, because the next release still has to be signed with the old key. See docs/RELEASING.md.
#
#   scripts/new-update-key.sh --replace ~/oryn-update-key-2.pem
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
PUBLIC_KEY="$ROOT/crates/oryn-core/src/update/release_key.pub"
REPO="og-response/Oryn"
REPLACE=false
if [ "${1:-}" = "--replace" ]; then
  REPLACE=true
  shift
fi
KEY="${1:?Name a file outside the repository for the private key}"

case "$(cd "$(dirname "$KEY")" && pwd -P)/" in
  "$(cd "$ROOT" && pwd -P)"/*) echo "Keep the private key outside the repository." >&2; exit 1 ;;
esac
if [ -e "$KEY" ]; then
  echo "$KEY already exists. Nothing was changed." >&2
  exit 1
fi
if ! $REPLACE && openssl pkey -pubin -in "$PUBLIC_KEY" -noout 2>/dev/null; then
  echo "Oryn already has a release key. Installed copies refuse updates signed with another one." >&2
  echo "To replace it, follow docs/RELEASING.md." >&2
  exit 1
fi

(umask 077 && openssl genpkey -algorithm ed25519 -out "$KEY")
if ! $REPLACE; then
  gh secret set UPDATE_SIGNING_KEY --repo "$REPO" --env release < "$KEY"
fi
openssl pkey -in "$KEY" -pubout -out "$PUBLIC_KEY"

echo "Done. Commit $PUBLIC_KEY."
if $REPLACE; then
  echo "The UPDATE_SIGNING_KEY secret still holds the old key. docs/RELEASING.md says when to change it."
fi
echo "Move $KEY to your password manager: GitHub never shows the secret again."
