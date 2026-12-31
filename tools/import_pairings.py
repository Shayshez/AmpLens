#!/usr/bin/env python3
"""Add drive pairings to data/amps.json from Priyan Perera's sheet
"FM9_amps_vendors_and_models" (Amp Models tab), compiled with Claude from Yek's guides.

Each amp gets "drive_pairs": the main drive to try, a few alternatives, a usage tip, and
the basis: "guide" (pairing from Yek's drive guide) or "suggested" (inferred).

Usage: python3 tools/import_pairings.py path/to/sheet.xlsx
"""

import json
import re
import sys
from pathlib import Path

import openpyxl

ROOT = Path(__file__).resolve().parent.parent
AMPS = ROOT / "data" / "amps.json"
DRIVES = ROOT / "data" / "drives.json"

COL_MODEL = "FM9 amp model"
COL_DRIVES = "Matching drive pedal(s) (FM9 Drive type; real pedal)"
COL_TIP = "Drive usage tip"
COL_BASIS = "Drive pairing basis"


def key(s):
    return re.sub(r"[^A-Z0-9+]", "", (s or "").upper())


def split_top(text, sep):
    """Split on sep, but not inside parentheses."""
    out, depth, cur = [], 0, ""
    i = 0
    while i < len(text):
        c = text[i]
        if c == "(":
            depth += 1
        elif c == ")":
            depth = max(0, depth - 1)
        if depth == 0 and text.startswith(sep, i):
            out.append(cur)
            cur = ""
            i += len(sep)
            continue
        cur += c
        i += 1
    out.append(cur)
    return [p.strip() for p in out if p.strip()]


def parse_drive(item, drive_names):
    """'Super OD (BOSS SD-1)' -> {'type': 'Super OD', 'pedal': 'BOSS SD-1'}"""
    m = re.match(r"^(.*?)\s*\((.*)\)\s*$", item)
    name, pedal = (m.group(1), m.group(2)) if m else (item, "")
    name = drive_names.get(key(name), name.strip())
    return {"type": name, "pedal": pedal.strip()} if pedal else {"type": name}


def main():
    sheet = sys.argv[1]
    wb = openpyxl.load_workbook(sheet, read_only=True, data_only=True)
    rows = list(wb["Amp Models"].iter_rows(values_only=True))
    header = rows[0]
    data = [dict(zip(header, r)) for r in rows[1:] if r and r[header.index(COL_MODEL)]]

    amps = json.loads(AMPS.read_text(encoding="utf-8"))
    drive_names = {key(d["name"]): d["name"] for d in json.loads(DRIVES.read_text(encoding="utf-8"))["amps"]}
    # Drive names the sheet spells differently ("Timothy" stays as is: the FM9 has three).
    drive_names.update({"BLACKGLASSB7K": "Blackglass 7K", "DISTORTIONDS1": "DS1 Distortion", "TIMOTHY": "Timothy"})
    by_key = {}
    for e in amps["amps"]:
        for n in [e["name"]] + list(e.get("aliases") or []):
            by_key.setdefault(key(n), e)
    # Names the sheet spells differently.
    renames = {"CAPTAINHOOK": "CAPTHOOK"}

    matched, unknown_drives = 0, set()
    for d in data:
        k = key(d[COL_MODEL])
        for a, b in renames.items():
            k = k.replace(a, b)
        e = by_key.get(k)
        if e is None:
            print("not matched:", d[COL_MODEL])
            continue
        text = str(d[COL_DRIVES] or "")
        main_part, _, also_part = text.partition("| Also:")
        main = [parse_drive(x, drive_names) for x in split_top(main_part, ";")]
        also = [parse_drive(x, drive_names) for x in split_top(also_part, ";")]
        for x in main + also:
            if key(x["type"]) not in drive_names:
                unknown_drives.add(x["type"])
        basis = "guide" if str(d[COL_BASIS]).strip().lower() == "guide" else "suggested"
        e["drive_pairs"] = {"main": main, "also": also, "tip": str(d[COL_TIP] or "").strip(), "basis": basis}
        matched += 1

    fields = amps.setdefault("fields", {})
    if isinstance(fields, dict):
        fields["drive_pairs"] = "Drives to try with this amp (main, also, tip, basis: guide or suggested)"
    sources = amps.setdefault("sources", [])
    note = "Drive pairings: sheet by Priyan Perera, compiled with Claude from Yek's drive and amp guides"
    if isinstance(sources, list) and note not in sources:
        sources.append(note)
    AMPS.write_text(json.dumps(amps, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"pairings added to {matched} amps")
    if unknown_drives:
        print("drive names not in drives.json:", sorted(unknown_drives))


if __name__ == "__main__":
    main()
