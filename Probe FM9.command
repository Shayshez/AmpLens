#!/bin/bash
# Records every SysEx message the FM9 sends (tempo/tuner hidden) to probe-log.txt.
# AmpLens sends nothing in this mode. Close this window to stop.
cd "$(dirname "$0")" || exit 1
[ -f "$HOME/.cargo/env" ] && source "$HOME/.cargo/env"
if ! command -v cargo >/dev/null 2>&1; then
  echo "Run 'Build AmpLens.command' first (it installs Rust)."; read -n 1 -s -r; exit 1
fi
echo "Recording to probe-log.txt ... close this window when done."
cargo run -q --release -p fractal-probe -- listen > probe-log.txt
