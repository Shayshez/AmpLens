"""Trim photos to the gear: cut away plain margins, keep the photo's own background.
No background removal. Photos with a transparent background are trimmed to the visible pixels."""
import sys, os, json
import numpy as np, cv2
from PIL import Image

MAX_SIDE = 600

def border(rgb, w=4):
    return np.concatenate([rgb[:w].reshape(-1, 3), rgb[-w:].reshape(-1, 3),
                           rgb[:, :w].reshape(-1, 3), rgb[:, -w:].reshape(-1, 3)]).astype(int)

def bbox_from(mask, frac):
    rows = np.where(mask.mean(axis=1) > frac)[0]
    cols = np.where(mask.mean(axis=0) > frac)[0]
    if len(rows) == 0 or len(cols) == 0:
        return None
    return cols[0], rows[0], cols[-1] + 1, rows[-1] + 1

def trim(src, dst, pad=0.015, tol=30):
    raw = Image.open(src)
    im = raw.convert("RGBA")
    a = np.array(im.getchannel("A"))
    h, w = a.shape
    if (a < 250).mean() > 0.02 and (a > 24).any():
        box = bbox_from(a > 24, 0.0)
        how = "alpha"
    else:
        im = raw.convert("RGB")
        rgb = np.array(im)
        b = border(rgb)
        bg = np.median(b, axis=0)
        near = (np.abs(b - bg).max(axis=1) <= tol).mean()
        box = None
        how = f"plain {near:.2f}"
        if near >= 0.5:
            mask = (np.abs(rgb.astype(int) - bg).max(axis=2) > tol).astype(np.uint8)
            mask = cv2.morphologyEx(mask, cv2.MORPH_OPEN, np.ones((3, 3), np.uint8))
            box = bbox_from(mask, 0.01)
    if box:
        x0, y0, x1, y1 = box
        p = int(max(x1 - x0, y1 - y0) * pad)
        x0, y0, x1, y1 = max(0, x0 - p), max(0, y0 - p), min(w, x1 + p), min(h, y1 + p)
        if (x1 - x0) * (y1 - y0) > 0.97 * w * h:
            box = None
        else:
            im = im.crop((x0, y0, x1, y1))
    im.thumbnail((MAX_SIDE, MAX_SIDE), Image.LANCZOS)
    im.save(dst, "WEBP", quality=90, method=6)
    return how, "trimmed" if box else "unchanged"

if __name__ == "__main__":
    srcroot, outroot = sys.argv[1], sys.argv[2]
    res = {}
    for k in ["amps", "drives", "cabs"]:
        os.makedirs(f"{outroot}/{k}", exist_ok=True)
        for f in sorted(os.listdir(f"{srcroot}/{k}")):
            if f.endswith(".json") or f.startswith(".") or f.startswith("fas."):
                continue
            dst = f"{outroot}/{k}/" + os.path.splitext(f)[0] + ".webp"
            res[f"{k}/{f}"] = trim(f"{srcroot}/{k}/{f}", dst)
    json.dump(res, open(f"{outroot}/results.json", "w"), indent=0)
    from collections import Counter
    print(Counter(v[1] for v in res.values()))
