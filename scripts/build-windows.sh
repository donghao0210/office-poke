#!/usr/bin/env bash
# Cross-compile the Windows installer (NSIS, x64) on macOS or Linux with
# cargo-xwin, as in Tauri's "Build Windows apps on Linux and macOS" guide.
#
#   scripts/build-windows.sh            # build only
#   scripts/build-windows.sh --upload   # build, then add it to the GitHub release
#
# Prerequisites
#   macOS:  brew install nsis llvm lld
#           (this script puts Homebrew's llvm and lld on PATH for you;
#            Apple's own clang can't build for Windows)
#   Linux:  sudo apt install nsis lld llvm clang
#   Both:   cargo install --locked cargo-xwin
#           rustup target add x86_64-pc-windows-msvc
# The first run downloads the Microsoft CRT and Windows SDK (cargo-xwin
# accepts their licence on your behalf) into its cache folder.
#
# Updater signing: set TAURI_SIGNING_PRIVATE_KEY (key text or a path to the
# key file) and TAURI_SIGNING_PRIVATE_KEY_PASSWORD.
set -euo pipefail
cd "$(dirname "$0")/.."

TARGET=x86_64-pc-windows-msvc

if [[ "$(uname)" == "Darwin" ]]; then
  command -v brew >/dev/null 2>&1 || { echo "Install Homebrew first: https://brew.sh" >&2; exit 1; }
  for f in llvm lld; do
    prefix=$(brew --prefix "$f" 2>/dev/null || true)
    [[ -n "$prefix" && -d "$prefix/bin" ]] && export PATH="$prefix/bin:$PATH"
  done
  HINT="brew install nsis llvm lld"
else
  HINT="sudo apt install nsis lld llvm clang"
fi

need() { command -v "$1" >/dev/null 2>&1 || { echo "Missing $1. Install it: $2" >&2; exit 1; }; }
need makensis "$HINT"
need clang-cl "$HINT"
need lld-link "$HINT"
need llvm-rc  "$HINT"
need llvm-lib "$HINT"
need cargo-xwin "cargo install --locked cargo-xwin"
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
