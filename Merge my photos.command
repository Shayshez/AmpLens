#!/bin/bash
# Double-click to copy the photos you added or replaced in AmpLens into the project,
# so they ship with the next release. Then commit in GitHub Desktop.
cd "$(dirname "$0")" || exit 1
/usr/bin/python3 tools/merge_photos.py
echo
read -n 1 -s -r -p "Press any key to close this window"
echo
