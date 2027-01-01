#!/usr/bin/env python3
"""Group the channels of one real amp, from Priyan Perera's "Amp Models" sheet.

The Fractal wiki often gives the cab only once for a group of channels (1959SLP Jumped has it,
1959SLP Normal and Treble don't). The sheet marks those groups: a row whose "Based on" says
"(same base amp as the group above it)" belongs to the group above.

For every group of two or more channels this writes, in data/amps.json:
  family          the group's first channel (same value for the whole group)
  original_cab, dynacab   filled in from the group where a channel has none,
                  with cab_from naming the channel they came from

It also writes ui/families.json for the app, and in ui/img/amps/index.json it gives the whole group one photo: the newest of your own photos
(u_*) in the group, else the first channel's photo, else any channel's.

Usage: python3 tools/import_families.py path/to/sheet.xlsx [mtimes.json]
"""

import json
import re
import sys
from pathlib import Path

import openpyxl

ROOT = Path(__file__).resolve().parent.parent
COL_NUM, COL_MODEL, COL_BASED = "#", "FM9 amp model", "Based on (real amp)"
RENAMES = {"CAPTAINHOOK": "CAPTHOOK"}
# Rows the sheet puts under the group above that are really a different amp: each of these
# starts a group of its own. Dizzy V4 Silver and Blue are two versions of the Diezel VH4;
# the 5150III 50W isn't the 100W Stealth.
SPLITS = {"DIZZYV4SILVER2", "515350WBLUE"}
CAB_FIELDS = ("original_cab", "dynacab")


def key(s):
    return re.sub(r"[^A-Z0-9+]", "", str(s or "").upper())


def read_groups(xlsx):
    ws = openpyxl.load_workbook(xlsx, read_only=True, data_only=True)["Amp Models"]
    rows = list(ws.iter_rows(values_only=True))
    head = [str(c or "") for c in rows[0]]
    i_num, i_model, i_based = head.index(COL_NUM), head.index(COL_MODEL), head.index(COL_BASED)
    data = [r for r in rows[1:] if isinstance(r[i_num], (int, float)) and r[i_model]]
    data.sort(key=lambda r: r[i_num])
    groups, current = [], None
    for r in data:
        follower = str(r[i_based] or "").strip().lower().startswith("(same base amp")
        k = key(r[i_model])
        for a, b in RENAMES.items():
            k = k.replace(a, b)
        if not follower or current is None or k in SPLITS:
            current = []
            groups.append(current)
        current.append(k)
    return [g for g in groups if len(g) > 1]


def main():
    xlsx = sys.argv[1]
    mtimes = json.loads(Path(sys.argv[2]).read_text()) if len(sys.argv) > 2 else {}
    amps_path = ROOT / "data" / "amps.json"
    amps = json.loads(amps_path.read_text(encoding="utf-8"))
    by_key = {}
    for e in amps["amps"]:
        for n in [e["name"]] + list(e.get("aliases") or []):
            by_key.setdefault(key(n), e)

    index_path = ROOT / "ui" / "img" / "amps" / "index.json"
    index = json.loads(index_path.read_text(encoding="utf-8"))

    # cab_from stays: on a second run the cabs filled in last time are already there.
    for e in amps["amps"]:
        e.pop("family", None)

    filled, photos_changed, unmatched = 0, 0, []
    for g in read_groups(xlsx):
        members = []
        for k in g:
            e = by_key.get(k)
            if e is None:
                unmatched.append(k)
            elif e not in members:
                members.append(e)
        if len(members) < 2:
            continue
        lead = members[0]
        for e in members:
            e["family"] = lead["name"]
        # Cabs: take them from the first channel that has them.
        source = next((e for e in members if any(e.get(f) for f in CAB_FIELDS)), None)
        if source:
            for e in members:
                if e is source or any(e.get(f) for f in CAB_FIELDS):
                    continue
                for f in CAB_FIELDS:
                    if source.get(f):
                        e[f] = source[f]
                e["cab_from"] = source["name"]
                filled += 1
        # Photo: one for the whole group.
        keys = [key(e["name"]) for e in members]
        files = [index[k] for k in keys if k in index]
        if not files:
            continue
        if any(f.startswith("fas-") for f in files):
            choice = next(f for f in files if f.startswith("fas-"))
        else:
            mine = [f for f in files if f.startswith("u_")]
            if mine:
                choice = max(mine, key=lambda f: (mtimes.get(f, 0), -files.index(f)))
            else:
                choice = index.get(keys[0]) or files[0]
        for k in keys:
            if index.get(k) != choice:
                index[k] = choice
                photos_changed += 1

    amps_path.write_text(json.dumps(amps, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    index_path.write_text(json.dumps(index, indent=0, ensure_ascii=False) + "\n", encoding="utf-8")
    groups = {}
    for e in amps["amps"]:
        if e.get("family"):
            groups.setdefault(e["family"], []).append(e["name"])
    (ROOT / "ui" / "families.json").write_text(json.dumps({
        "about": "Channels of the same real amp, grouped as in Priyan Perera's amp sheet. Made by tools/import_families.py.",
        "families": groups}, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")
    fams = len(groups)
    print(f"{fams} amps with more than one channel. Cabs filled in for {filled} channels; "
          f"{photos_changed} photo entries now follow their group.")
    if unmatched:
        print("Not in data/amps.json:", ", ".join(unmatched))


if __name__ == "__main__":
    main()
