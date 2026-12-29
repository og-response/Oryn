#!/usr/bin/env bash
# Makes the key that signs updates: the public half goes into the source, the private half into
# the UPDATE_SIGNING_KEY secret of the repository and into the file you name.
#
#   scripts/new-update-key.sh ~/oryn-update-key.pem
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
PUBLIC_KEY="$ROOT/crates/oryn-core/src/update/release_key.pub"
REPO="og-response/Oryn"
KEY="${1:?Name a file outside the repository for the private key}"

case "$(cd "$(dirname "$KEY")" && pwd -P)/" in
  "$(cd "$ROOT" && pwd -P)"/*) echo "Keep the private key outside the repository." >&2; exit 1 ;;
esac
if [ -e "$KEY" ]; then
  echo "$KEY already exists. Nothing was changed." >&2
  exit 1
fi
if openssl pkey -pubin -in "$PUBLIC_KEY" -noout 2>/dev/null; then
  echo "Oryn already has a release key. Installed copies refuse updates signed with another one." >&2
  echo "To replace it anyway, read docs/RELEASING.md first." >&2
  exit 1
fi

(umask 077 && openssl genpkey -algorithm ed25519 -out "$KEY")
gh secret set UPDATE_SIGNING_KEY --repo "$REPO" < "$KEY"
openssl pkey -in "$KEY" -pubout -out "$PUBLIC_KEY"

echo "Done. Commit $PUBLIC_KEY."
echo "Move $KEY to your password manager: GitHub never shows the secret again."
