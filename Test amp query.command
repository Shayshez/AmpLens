#!/bin/bash
# Asks the FM9 for Amp 1's model and saves the answer, with the amp name you type, to amp-test.txt.
cd "$(dirname "$0")" || exit 1
[ -f "$HOME/.cargo/env" ] && source "$HOME/.cargo/env"
echo "Compiling the test tool if needed..."
cargo build -q --release -p fractal-probe || { read -n 1 -s -r; exit 1; }
echo
read -r -p "Which amp is selected on Amp 1 in FM9-Edit (and which channel)? " NAME
{
  echo "=== $NAME"
  ./target/release/fractal-probe amp 58 | grep -E "^->|12 01 10 00 3A 00 0A 00"
  ./target/release/fractal-probe status | grep -E "12 13 "
} | tee -a amp-test.txt
echo
echo "Saved. Change the amp in FM9-Edit and run this again, or close the window."
read -n 1 -s -r -p "Press any key to close"
