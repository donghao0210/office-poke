#!/usr/bin/env bash
# Cross-compile the Windows installer (NSIS, x64) on Linux with cargo-xwin,
# as described in Tauri's "Windows installer on Linux" guide.
#
#   scripts/build-windows.sh            # build only
#   scripts/build-windows.sh --upload   # build, then add it to the GitHub release
#
# Prerequisites (Ubuntu/Debian):
#   sudo apt install nsis lld llvm clang
#   cargo install --locked cargo-xwin
#   rustup target add x86_64-pc-windows-msvc
# The first run downloads the Microsoft CRT and Windows SDK (cargo-xwin
# accepts their licence on your behalf) into ~/.cache/cargo-xwin.
#
# Updater signing: set TAURI_SIGNING_PRIVATE_KEY (key text or a path to the
# key file) and TAURI_SIGNING_PRIVATE_KEY_PASSWORD (may be empty).
set -euo pipefail
cd "$(dirname "$0")/.."

TARGET=x86_64-pc-windows-msvc
need() { command -v "$1" >/dev/null 2>&1 || { echo "Missing $1. $2" >&2; exit 1; }; }
need makensis "Install it: sudo apt install nsis"
need lld-link "Install it: sudo apt install lld"
need llvm-rc  "Install it: sudo apt install llvm"
need clang    "Install it: sudo apt install clang"
need cargo-xwin "Install it: cargo install --locked cargo-xwin"
: "${TAURI_SIGNING_PRIVATE_KEY:?Set TAURI_SIGNING_PRIVATE_KEY (updater key text or path)}"
export TAURI_SIGNING_PRIVATE_KEY_PASSWORD="${TAURI_SIGNING_PRIVATE_KEY_PASSWORD-}"

rustup target add "$TARGET" >/dev/null
npm ci --no-audit --no-fund
npx tauri build --runner cargo-xwin --target "$TARGET" --bundles nsis

VERSION=$(node -p "require('./src-tauri/tauri.conf.json').version")
SRC="src-tauri/target/$TARGET/release/bundle/nsis/Office Poke_${VERSION}_x64-setup.exe"
OUT=dist
mkdir -p "$OUT"
EXE="$OUT/OfficePoke_${VERSION}_x64-setup.exe"
cp "$SRC" "$EXE"
cp "$SRC.sig" "$EXE.sig"
echo "Built $EXE"

if [[ "${1:-}" == "--upload" ]]; then
  node scripts/release-add.mjs --tag "v$VERSION" --asset "$EXE" --sig "$EXE.sig" --platform windows-x86_64
fi
