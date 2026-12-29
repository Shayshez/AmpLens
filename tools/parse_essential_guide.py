"""Parse the 'Essential Amplifier Library Guide' PDF into structured amp entries.

Only factual fields are extracted (model it's based on, original cab, DynaCab,
controls, tubes, tonestack location). The guide's notes/tips prose is not copied.
"""
import json, re, sys
import pymupdf as fitz

LABELS = ["Model:", "Orig Cab:", "DynaCab:", "Controls:", "Preamp tubes:",
          "Power tubes:", "Tonestack location:", "Notes:", "Note:", "Tips:"]
KEEP = {"Model:": "based_on", "Orig Cab:": "original_cab", "DynaCab:": "dynacab",
        "Controls:": "controls", "Preamp tubes:": "preamp_tubes",
        "Power tubes:": "power_tubes", "Tonestack location:": "tonestack"}

def spans_of(page):
    out = []
    for b in page.get_text("dict")["blocks"]:
        for l in b.get("lines", []):
            for s in l["spans"]:
                t = s["text"]
                if t.strip():
                    out.append(dict(x=s["bbox"][0], y=s["bbox"][1], x1=s["bbox"][2],
                                    font=s["font"], size=s["size"], t=t))
    return out

def parse(path):
    doc = fitz.open(path)
    entries = {}
    for pno in range(4, doc.page_count):
        sp = spans_of(doc[pno])
        heads = [s for s in sp if "Bold" in s["font"] and s["size"] > 20]
        # group header spans into lines
        heads.sort(key=lambda s: (round(s["y"]), s["x"]))
        lines = []
        for s in heads:
            if lines and abs(lines[-1]["y"] - s["y"]) < 4 and -5 < s["x"] - lines[-1]["x1"] < 60:
                lines[-1]["t"] += s["t"]; lines[-1]["x1"] = s["x1"]
            else:
                lines.append(dict(s))
        # a header number can sit in its own text line: attach it to the name beside it
        nums = [ln for ln in lines if re.fullmatch(r"\s*\d{3}\s*", ln["t"])]
        for nl in nums:
            cands = [ln for ln in lines if ln is not nl and not re.match(r"\s*\d{3}", ln["t"])
                     and abs(ln["y"] - nl["y"]) < 30 and 0 < ln["x"] - nl["x"] < 250]
            if cands:
                c = min(cands, key=lambda ln: abs(ln["y"] - nl["y"]) + abs(ln["x"] - nl["x"]) / 10)
                c["t"] = nl["t"].strip() + " " + c["t"]; c["x"] = nl["x"]
                lines.remove(nl)
        hdrs = []
        for ln in lines:
            m = re.match(r"\s*(\d{3})\s*(.*)", ln["t"])
            if m:
                hdrs.append(dict(num=int(m.group(1)), name=m.group(2).strip(), x=ln["x"], y=ln["y"], x1=ln["x1"]))
            elif hdrs and abs(ln["x"] - hdrs[-1]["x"]) < 120 and 0 < ln["y"] - hdrs[-1]["y"] < 40:
                hdrs[-1]["name"] += " " + ln["t"].strip()   # wrapped header line
        labels = []
        for s in sp:
            t = s["t"].strip()
            for L in LABELS:
                if t.startswith(L):
                    labels.append(dict(s, label=L, rest=t[len(L):].strip()))
                    break
        for h in hdrs:
            # next header in same column
            same_col = [o for o in hdrs if o is not h and abs(o["x"] - h["x"]) < 120 and o["y"] > h["y"]]
            ylim = min([o["y"] for o in same_col], default=1e9)
            mine = [L for L in labels if abs(L["x"] - h["x"]) < 120 and h["y"] < L["y"] < ylim]
            mine.sort(key=lambda L: L["y"])
            rec = {"num": h["num"], "name": re.sub(r"\s+", " ", h["name"])}
            for i, L in enumerate(mine):
                if L["label"] not in KEEP:
                    continue
                nexty = mine[i + 1]["y"] if i + 1 < len(mine) else ylim
                parts = [L["rest"]] if L["rest"] else []
                # same line values to the right
                parts += [s["t"].strip() for s in sp if abs(s["y"] - L["y"]) < 4 and L["x1"] - 2 <= s["x"] < L["x"] + 330 and s is not L and "Bold" not in s["font"]]
                # continuation lines (indented) before the next label
                cont = sorted([s for s in sp if L["y"] + 8 < s["y"] < min(nexty, L["y"] + 45) - 2
                               and L["x"] + 5 < s["x"] < L["x"] + 330 and "Bold" not in s["font"]
                               and s["font"] != "Webdings"], key=lambda s: (round(s["y"]), s["x"]))
                parts += [s["t"].strip() for s in cont]
                val = re.sub(r"\s+", " ", " ".join(parts)).strip(" ,")
                if val:
                    rec[KEEP[L["label"]]] = val
            entries[h["num"]] = rec
    return [entries[k] for k in sorted(entries)]

if __name__ == "__main__":
    data = parse(sys.argv[1])
    json.dump(data, open(sys.argv[2], "w"), ensure_ascii=False, indent=1)
    print(len(data), "entries")
    missing = [d["num"] for d in data if "based_on" not in d]
    print("missing based_on:", missing)
    nums = {d["num"] for d in data}
    print("missing numbers:", [n for n in range(1, 332) if n not in nums])
