#!/usr/bin/env bash
# Builds the new window (crates/oryn-ui) as a macOS app at the path it is given,
# for example: scripts/package-window.sh "dist/Oryn Window.app"
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APP="${1:?the path of the app to make}"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)"
UI="$ROOT/crates/oryn-ui"

# A crate apart from the workspace, with a Cargo.lock and a target folder of its own.
TARGET="${CARGO_TARGET_DIR:-$UI/target}"
mkdir -p "$TARGET"
TARGET="$(cd "$TARGET" && pwd)"
(cd "$UI" && CARGO_TARGET_DIR="$TARGET" cargo build --release --locked --bin oryn-window)

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$TARGET/release/oryn-window" "$APP/Contents/MacOS/oryn-window"
cp "$ROOT/crates/oryn-app/packaging/icons/icon.icns" "$APP/Contents/Resources/icon.icns"
sed "s/@VERSION@/$VERSION/g" "$UI/packaging/Info.plist" > "$APP/Contents/Info.plist"

if [ -n "${MACOS_SIGNING_IDENTITY:-}" ]; then
  codesign --force --options runtime --timestamp -s "$MACOS_SIGNING_IDENTITY" "$APP"
else
  codesign --force -s - "$APP"
fi
