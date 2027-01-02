#!/usr/bin/env bash
set -euo pipefail

OUT="${1:?Name a folder for the keys}"
KEYS="crates/oryn-core/src/update"

TAG="$(gh release view --repo "$GITHUB_REPOSITORY" --json tagName --jq .tagName)"
git fetch --quiet --depth 1 origin "refs/tags/$TAG"
mkdir -p "$OUT"

take() {
  local name="$1" variable="$2"
  if [ -z "$(git ls-tree --name-only FETCH_HEAD "$KEYS/$name")" ]; then
    echo "$TAG carries no $name. Its signatures are checked with the key in this source."
    return
  fi
  git show "FETCH_HEAD:$KEYS/$name" > "$OUT/$name"
  echo "$variable=$OUT/$name" >> "$GITHUB_ENV"
  echo "Signatures are checked with $name of $TAG."
}

take release_key.pub UPDATE_PUBLIC_KEY
take release_key_ml_dsa_65.pub UPDATE_PUBLIC_KEY_ML_DSA_65
