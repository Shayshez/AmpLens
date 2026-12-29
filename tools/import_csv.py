#!/usr/bin/env python3
"""Merge amp data from a CSV file (e.g. a Google Sheet exported as CSV) into an amps JSON file.

    python3 tools/import_csv.py sheet.csv data/amps.json            # update the bundled list
    python3 tools/import_csv.py sheet.csv amps.user.json --new      # make a personal override file

Column headers are matched loosely. Recognised (case-insensitive):
    name:         "name", "amp name", "model", "fractal name"
    based_on:     "based on", "real amp", "original"
    original_cab, dynacab, controls, preamp_tubes, power_tubes, tonestack, image, notes_link
Rows whose name already exists update only the fields that are non-empty in the CSV.
"""
import argparse, csv, json, re, sys
from pathlib import Path

ALIASES = {
    "name": ["name", "amp name", "amp", "model", "fractal name", "model name"],
    "based_on": ["based on", "based_on", "real amp", "original amp", "original"],
    "original_cab": ["original cab", "orig cab", "cab"],
    "dynacab": ["dynacab"],
    "controls": ["controls"],
    "preamp_tubes": ["preamp tubes", "preamp"],
    "power_tubes": ["power tubes", "power"],
    "tonestack": ["tonestack", "tonestack location"],
    "image": ["image", "photo", "picture"],
}

def key(name):
    return re.sub(r"[^A-Z0-9+]", "", name.upper())

def map_headers(headers):
    out = {}
    for i, h in enumerate(headers):
        h2 = h.strip().lower()
        for field, names in ALIASES.items():
            if h2 in names and field not in out.values():
                out[i] = field
                break
    return out

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("csv")
    ap.add_argument("json")
    ap.add_argument("--new", action="store_true", help="create the JSON file if it does not exist")
    a = ap.parse_args()

    path = Path(a.json)
    if path.exists():
        doc = json.loads(path.read_text(encoding="utf-8"))
    elif a.new:
        doc = {"schema": 1, "kind": "amp", "amps": []}
    else:
        sys.exit(f"{path} not found (use --new to create it)")

    index = {key(e["name"]): e for e in doc["amps"]}
    with open(a.csv, newline="", encoding="utf-8-sig") as f:
        rows = list(csv.reader(f))
    cols = map_headers(rows[0])
    if "name" not in cols.values():
        sys.exit(f"no name column found in headers: {rows[0]}")

    added = updated = 0
    for row in rows[1:]:
        rec = {cols[i]: v.strip() for i, v in enumerate(row) if i in cols and v.strip()}
        if not rec.get("name"):
            continue
        k = key(rec["name"])
        if k in index:
            changed = {f: v for f, v in rec.items() if f != "name" and index[k].get(f) != v}
            if changed:
                index[k].update(changed)
                updated += 1
        else:
            doc["amps"].append(rec)
            index[k] = rec
            added += 1

    doc["amps"].sort(key=lambda e: e["name"].upper())
    path.write_text(json.dumps(doc, ensure_ascii=False, indent=2), encoding="utf-8")
    print(f"{added} added, {updated} updated, {len(doc['amps'])} total -> {path}")

if __name__ == "__main__":
    main()
