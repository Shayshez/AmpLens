#!/usr/bin/env python3
"""Copy the photos you added or replaced in AmpLens into the project, so they ship with
the next release.

AmpLens keeps your own photos in its app data folder, outside the project. This script
copies the ones that are new or changed since the last merge into ui/img/{amps,drives,cabs}/
as u_<KEY>.jpg (600 px on the long side), and points that folder's index.json at them.

A photo for one channel of an amp goes to all its channels (see tools/import_families.py).

Once a photo is in the project, its copy in the app data folder moves to photos/Merged, so
AmpLens shows the project's version (the bundled photos are cut out and trimmed; your own
copy would cover that). Nothing is deleted.

Run it with "Merge my photos.command" in the project folder, then commit.
"""

import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_SOURCE = Path.home() / "Library/Application Support/guru.synthesis.amplens/photos"
EXTS = {".jpg", ".jpeg", ".png", ".webp", ".gif", ".avif", ".heic"}
KINDS = [("amps", "amps.json"), ("drives", "drives.json"), ("cabs", "cabs.json")]
MAX_SIDE = 600
# What was merged, with each source photo's modification time (kept in the project).
MANIFEST = ROOT / "tools" / "merged-photos.json"


def name_key(s: str) -> str:
    """The same key AmpLens uses for photo file names."""
    return re.sub(r"[^A-Z0-9+]", "", (s or "").upper())


def known_keys():
    """Which models (and their other names) belong to which photo folder."""
    keys = {}
    for folder, data_file in KINDS:
        found = set()
        data = json.loads((ROOT / "data" / data_file).read_text(encoding="utf-8"))
        for entry in data.get("amps", []):
            for name in [entry.get("name", "")] + list(entry.get("aliases") or []):
                if name:
                    found.add(name_key(name))
        index = ROOT / "ui" / "img" / folder / "index.json"
        if index.exists():
            found.update(json.loads(index.read_text(encoding="utf-8")).keys())
        keys[folder] = found
    return keys


def convert(src: Path, dst: Path) -> bool:
    """Resize to MAX_SIDE and save as JPEG: sips on a Mac, Pillow elsewhere."""
    if shutil.which("sips"):
        r = subprocess.run(
            ["sips", "-s", "format", "jpeg", "-s", "formatOptions", "82", "-Z", str(MAX_SIDE), str(src), "--out", str(dst)],
            capture_output=True,
            text=True,
        )
        return r.returncode == 0 and dst.exists()
    try:
        from PIL import Image
    except ImportError:
        return False
    try:
        with Image.open(src) as im:
            im = im.convert("RGB")
            im.thumbnail((MAX_SIDE, MAX_SIDE))
            im.save(dst, "JPEG", quality=82)
        return True
    except Exception:
        return False


def main():
    source = Path(sys.argv[1]).expanduser() if len(sys.argv) > 1 else DEFAULT_SOURCE
    if not source.is_dir():
        print(f"AmpLens's photo folder wasn't found:\n  {source}\nAdd a photo in AmpLens first.")
        return 1

    keys = known_keys()
    # Channels of one real amp share a photo (data/amps.json "family").
    siblings = {}
    amps_data = json.loads((ROOT / "data" / "amps.json").read_text(encoding="utf-8"))["amps"]
    for e in amps_data:
        if e.get("family"):
            siblings.setdefault(e["family"], []).append(e["name"])
    family_keys = {}
    for names in siblings.values():
        ks = [re.sub(r"[^A-Z0-9+]", "", n.upper()) for n in names]
        for k in ks:
            family_keys[k] = ks
    manifest = json.loads(MANIFEST.read_text(encoding="utf-8")) if MANIFEST.exists() else {}
    indexes = {}
    added, updated, unknown, failed, hidden, retired = [], [], [], [], [], []
    merged_dir = source / "Merged"

    def retire(src: Path):
        """Move a merged photo out of the way, so the project's version shows."""
        merged_dir.mkdir(exist_ok=True)
        dest = merged_dir / src.name
        n = 1
        while dest.exists():
            dest = merged_dir / f"{src.stem}-{n}{src.suffix}"
            n += 1
        shutil.move(str(src), dest)
        retired.append(src.name)

    for src in sorted(source.iterdir()):
        if not src.is_file() or src.name.startswith("."):
            continue
        if src.suffix.lower() == ".none":
            hidden.append(src.stem)
            continue
        if src.suffix.lower() not in EXTS:
            continue
        key = src.stem
        folder = next((f for f, _ in KINDS if key in keys[f]), None)
        if folder is None:
            unknown.append(src.name)
            continue

        img_dir = ROOT / "ui" / "img" / folder
        # Fractal's own models use the generic amp or pedal illustration: keep it.
        index_file = img_dir / "index.json"
        current = json.loads(index_file.read_text(encoding="utf-8")) if index_file.exists() else {}
        if str(current.get(key, "")).startswith("fas-"):
            retire(src)
            continue
        existing = [p for p in img_dir.glob(f"u_{key}.*") if p.suffix.lower() in EXTS]
        mtime = int(src.stat().st_mtime)
        if f"{folder}/{key}" in manifest:
            unchanged = mtime <= manifest[f"{folder}/{key}"] and existing
        else:  # merged before this record existed: compare with the file's date
            unchanged = existing and all(p.stat().st_mtime >= mtime for p in existing)
        if unchanged:
            manifest[f"{folder}/{key}"] = max(mtime, manifest.get(f"{folder}/{key}", 0))
            retire(src)
            continue

        target = img_dir / f"u_{key}.jpg"
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "out.jpg"
            if not convert(src, out):
                failed.append(src.name)
                continue
            img_dir.mkdir(parents=True, exist_ok=True)
            shutil.move(str(out), target)
        for old in existing:
            if old != target:
                old.unlink()

        if folder not in indexes:
            path = img_dir / "index.json"
            indexes[folder] = json.loads(path.read_text(encoding="utf-8")) if path.exists() else {}
        (updated if existing else added).append(f"{folder}/{key}")
        indexes[folder][key] = target.name
        if folder == "amps":
            for k in family_keys.get(key, []):
                indexes[folder][k] = target.name
        manifest[f"{folder}/{key}"] = mtime
        retire(src)

    MANIFEST.write_text(json.dumps(dict(sorted(manifest.items())), indent=0) + "\n", encoding="utf-8")
    for folder, index in indexes.items():
        path = ROOT / "ui" / "img" / folder / "index.json"
        path.write_text(json.dumps(index, indent=0, ensure_ascii=False) + "\n", encoding="utf-8")

    print(f"New photos: {len(added)}")
    for k in added:
        print("  +", k)
    print(f"Replaced photos: {len(updated)}")
    for k in updated:
        print("  *", k)
    if unknown:
        print(f"Not matched to an amp, drive or cab (skipped): {', '.join(unknown)}")
    if failed:
        print(f"Couldn't convert (skipped): {', '.join(failed)}")
    if hidden:
        print(f"Set to 'No photo' in AmpLens (left as they are in the project): {', '.join(hidden)}")
    if retired:
        print(f"Moved to AmpLens's photos/Merged folder (the project's copy shows now): {len(retired)}")
    if not (added or updated):
        print("Nothing new to merge.")
    else:
        print("\nDone. Commit the changes in GitHub Desktop to include them in the next release.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
