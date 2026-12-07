#!/usr/bin/env bash
# Build the universal (Apple Silicon + Intel) macOS app and .dmg on a Mac,
# plus the updater bundle, and optionally add them to the GitHub release.
#
#   scripts/build-mac.sh            # build only
#   scripts/build-mac.sh --upload   # build, then add it to the GitHub release
#
# Prerequisites:
#   xcode-select --install          # Xcode command line tools
#   Rust (https://rustup.rs), Node 20+, and the GitHub CLI (`gh auth login`)
#   rustup target add aarch64-apple-darwin x86_64-apple-darwin
#
# Updater signing: set TAURI_SIGNING_PRIVATE_KEY (key text or a path to the
# key file) and TAURI_SIGNING_PRIVATE_KEY_PASSWORD (may be empty).
# The app is ad-hoc signed only (no Apple Developer ID); see the README for
# the first-launch steps.
set -euo pipefail
cd "$(dirname "$0")/.."

[[ "$(uname)" == "Darwin" ]] || { echo "Run this on a Mac." >&2; exit 1; }
xcode-select -p >/dev/null 2>&1 || { echo "Install the Xcode command line tools: xcode-select --install" >&2; exit 1; }
: "${TAURI_SIGNING_PRIVATE_KEY:?Set TAURI_SIGNING_PRIVATE_KEY (updater key text or path)}"
export TAURI_SIGNING_PRIVATE_KEY_PASSWORD="${TAURI_SIGNING_PRIVATE_KEY_PASSWORD-}"

rustup target add aarch64-apple-darwin x86_64-apple-darwin >/dev/null
npm ci --no-audit --no-fund
npx tauri build --target universal-apple-darwin --bundles app,dmg

VERSION=$(node -p "require('./src-tauri/tauri.conf.json').version")
B=src-tauri/target/universal-apple-darwin/release/bundle
OUT=dist
mkdir -p "$OUT"
TGZ="$OUT/OfficePoke_${VERSION}_universal.app.tar.gz"
DMG="$OUT/OfficePoke_${VERSION}_universal.dmg"
cp "$B/macos/Office Poke.app.tar.gz" "$TGZ"
cp "$B/macos/Office Poke.app.tar.gz.sig" "$TGZ.sig"
cp "$B/dmg/Office Poke_${VERSION}_universal.dmg" "$DMG"
echo "Built $DMG and $TGZ"

if [[ "${1:-}" == "--upload" ]]; then
  node scripts/release-add.mjs --tag "v$VERSION" --asset "$TGZ" --sig "$TGZ.sig" \
    --platform darwin-aarch64 --platform darwin-x86_64 --extra "$DMG"
fi
