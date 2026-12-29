#!/bin/bash
# Double-click to build AmpLens on this Mac and install it in Applications.
# First run takes 10-15 minutes (installs Rust and the Tauri tools); later runs are quick.
cd "$(dirname "$0")" || exit 1
pause() { echo; read -n 1 -s -r -p "Press any key to close this window"; echo; }
trap 'echo; echo "Something went wrong (see the messages above)."; pause' ERR
set -e
echo "== AmpLens build =="

if ! xcode-select -p >/dev/null 2>&1; then
  echo "Installing Apple's Command Line Tools. A window will open: click Install."
  echo "When it finishes, double-click this script again."
  xcode-select --install || true
  pause; exit 0
fi

[ -f "$HOME/.cargo/env" ] && source "$HOME/.cargo/env"
if ! command -v cargo >/dev/null 2>&1; then
  echo "Installing Rust (one time)..."
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
  source "$HOME/.cargo/env"
fi

if ! cargo tauri --version >/dev/null 2>&1; then
  echo "Installing the Tauri build tool (one time, a few minutes)..."
  cargo install tauri-cli --version "^2" --locked
fi

echo "Building AmpLens..."
cargo tauri build --bundles app

APP="target/release/bundle/macos/AmpLens.app"
DEST="/Applications"
[ -w "$DEST" ] || DEST="$HOME/Applications"
mkdir -p "$DEST"
rm -rf "$DEST/AmpLens.app"
cp -R "$APP" "$DEST/"
echo
echo "Done: $DEST/AmpLens.app"
open "$DEST/AmpLens.app"
pause
