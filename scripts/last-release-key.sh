#!/usr/bin/env bash
# Writes the public key of the last published release to the file you name, and tells the next
# steps of the workflow to check signatures with it. The first signed release has no key before
# it, so the one in the source is used. See docs/RELEASING.md.
set -euo pipefail

OUT="${1:?Name the file for the key}"
KEY="crates/oryn-core/src/update/release_key.pub"

TAG="$(gh release view --repo "$GITHUB_REPOSITORY" --json tagName --jq .tagName)"
git fetch --quiet --depth 1 origin "refs/tags/$TAG"
if [ -z "$(git ls-tree --name-only FETCH_HEAD "$KEY")" ]; then
  echo "$TAG carries no key. The signatures are checked with the key in this source."
  exit 0
fi
git show "FETCH_HEAD:$KEY" > "$OUT"
echo "UPDATE_PUBLIC_KEY=$OUT" >> "$GITHUB_ENV"
echo "The signatures are checked with the key of $TAG."
