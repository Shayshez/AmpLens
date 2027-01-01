#!/usr/bin/env python3
"""Factory and Legacy IR cabs, from a saved copy of the Fractal wiki's "Cab models" page.

1. Writes data/factory_cabs.json: every cab in Factory 1, Factory 2 and Legacy by slot, with
   what the real cab is. AmpLens uses it to name the IRs of a Cab block in Legacy mode.
2. Suggests factory IRs for each amp in data/amps.json ("factory_cabs"): up to three groups of
   IRs that match the amp's original cab and suggested DynaCab by size, brand, speakers and
   name. A suggestion to try, not a rule; amps without a known cab get none.

Usage: python3 tools/import_factory_cabs.py "Cab models - Fractal Audio Wiki.html"
Needs beautifulsoup4 (pip install beautifulsoup4).
"""

import json
import re
import sys
from collections import OrderedDict
from pathlib import Path

from bs4 import BeautifulSoup

ROOT = Path(__file__).resolve().parent.parent
SOURCE = "https://wiki.fractalaudio.com/wiki/index.php?title=Cab_models"
BANKS = {"Factory Bank 1": "Factory 1", "Factory Bank 2": "Factory 2", "Legacy Bank": "Legacy"}

BRANDS = set("""marshall fender mesa boogie vox engl bogner soldano friedman diezel peavey evh orange hiwatt
matchless carr dumble supro ampeg gibson magnatone victoria swart morgan budda splawn revv fryette
laney randall carvin suhr bludotone carol-ann mojotone trainwreck komet naylor""".split())
STOP = set("""channel chnl channels with based normal bright treble jumpered jumper model amp head combo reissue
custom mode lead clean crunch rhythm high gain vintage modern blue silver green orange purple yellow
black white gold mark later early power tubes voice left right input sensitivity style switch engaged
version the and""".split())
SPEAKER = re.compile(r"(g12[a-z0-9-]*|v30|vintage 30|greenback|creamback|alnico|evm ?12l|ev ?12l|jensen|p12[a-z]*|c12[a-z]*|eminence|scholz|fane)")
CHANNEL_WORDS = re.compile(r"\b(NORMAL|BRIGHT|JUMPED|TREBLE|BASS|CLEAN|LEAD|RHYTHM|HIGH|LOW|HI|LO|CRUNCH|FAT|MODERN|VINTAGE|"
                           r"RED|GREEN|BLUE|ORANGE|YELLOW|PURPLE|SILVER|OD1|OD2|OD|[1-4]|[A-D]|PAB|MID|DEEP|BOOST|SHRED|RI|MOD)\b")


def norm(s):
    return re.sub(r"[^a-z0-9+]", "", s.lower())


def words(s):
    return set(re.findall(r"[a-z0-9+]+", s.lower()))


def read_page(path):
    soup = BeautifulSoup(Path(path).read_text(encoding="utf-8", errors="replace"), "html.parser")
    content = soup.select_one("#mw-content-text") or soup
    bank, heading, rows = None, None, []
    for node in content.find_all(["h2", "h3", "table"]):
        text = node.get_text(" ", strip=True)
        if node.name == "h2":
            bank, heading = BANKS.get(text), None
            continue
        if node.name == "h3":
            heading = text
            continue
        trs = node.find_all("tr")
        head = [x.get_text(" ", strip=True) for x in trs[0].find_all(["th", "td"])] if trs else []
        if not bank or head[:2] != ["Slot", "Cab name"]:
            continue
        prev = node.find_previous(["p", "h3", "dl"])
        caption = prev.get_text(" ", strip=True) if prev is not None and prev.name != "h3" else ""
        for tr in trs[1:]:
            td = [x.get_text(" ", strip=True) for x in tr.find_all(["td", "th"])]
            if len(td) < 2 or not td[0].isdigit():
                continue
            rows.append({"bank": bank, "slot": int(td[0]), "name": td[1], "extra": td[2] if len(td) > 2 else "",
                         "caption": caption, "heading": heading})
    return rows


def build_list(rows):
    banks = {b: {} for b in BANKS.values()}
    for r in rows:
        e = banks[r["bank"]].setdefault(str(r["slot"]), {"name": r["name"]})
        if r["bank"] != "Legacy":
            if r["extra"]:
                e["by"] = r["extra"]
            if r["caption"] and not r["caption"].startswith("Tip:"):
                e.setdefault("about", r["caption"])
        elif len(r["extra"]) > 12:
            e.setdefault("about", r["extra"])
    return banks


def stem(names):
    toks = [n.split() for n in names]
    out = []
    for i, t in enumerate(toks[0]):
        if all(len(x) > i and x[i] == t for x in toks):
            out.append(t)
        else:
            break
    return out


def candidates(rows):
    """Groups of factory IRs (one per description on the wiki) and single Legacy IRs."""
    out = []
    for bank in ("Factory 1", "Factory 2"):
        groups = OrderedDict()
        for r in rows:
            if r["bank"] == bank:
                groups.setdefault(r["caption"], []).append(r)
        for caption, rs in groups.items():
            st = stem([r["name"] for r in rs])
            size = (re.match(r"\d+x\d+", rs[0]["name"]) or [""])[0]
            out.append({"bank": bank, "size": size, "name": " ".join(st[1:]) if len(st) > 1 else rs[0]["name"],
                        "label": " ".join(st) if st else rs[0]["name"], "alias": "", "desc": caption,
                        "slots": [r["slot"] for r in rs]})
    legacy = OrderedDict()
    for r in rows:
        if r["bank"] == "Legacy":
            e = legacy.setdefault(r["slot"], {"name": r["name"], "groups": [], "comment": ""})
            if r["heading"] and r["heading"] not in e["groups"]:
                e["groups"].append(r["heading"])
            if len(r["extra"]) > len(e["comment"]):
                e["comment"] = r["extra"]
    for slot, e in legacy.items():
        size = (re.match(r"\d+x\d+", e["name"]) or [""])[0]
        out.append({"bank": "Legacy", "size": size, "name": re.sub(r"^\d+x\d+\s*", "", e["name"]), "label": e["name"],
                    "alias": " ".join(e["groups"]), "desc": (" ".join(e["groups"]) + ". " + e["comment"]).strip(". "),
                    "slots": [slot]})
    return out


def amp_terms(amp):
    base = CHANNEL_WORDS.sub("", amp["name"].upper())
    return [t for t in re.findall(r"[A-Z0-9+'-]+", base) if len(t) >= 3]


def score(amp, c, cands):
    cab_text = (amp.get("original_cab") or "") + " " + (amp.get("dynacab") or "")
    sizes = set(re.findall(r"\d+x\d+", cab_text.lower().replace("×", "x")))
    if not sizes or c["size"] not in sizes:
        return 0
    s = 2
    name = norm(c["name"] + " " + c["alias"])
    for t in amp_terms(amp):
        tn = norm(t)
        if len(tn) >= 4 and tn in name:
            common = sum(1 for g in cands if tn in norm(g["name"] + " " + g["alias"]))
            s += 4 if common <= 3 else 1
            break
    both = norm(c["name"] + " " + c["desc"])
    for t in re.findall(r"[A-Za-z0-9+]+", re.sub(r"^\d+x\d+", "", amp.get("dynacab") or "")):
        tn = norm(t)
        if len(tn) >= 4 and not tn.isalpha() and tn in both:
            s += 3
            break
    desc_words = words(c["desc"])
    real_words = words(amp.get("based_on") or "")
    # The cab's own brand counts most; the amp's brand (or the amp it's based on) less.
    if any(b in desc_words for b in BRANDS if b in words(cab_text)):
        s += 3
    elif any(b in desc_words for b in BRANDS if b in real_words):
        s += 1
    model_words = {w for w in real_words if len(w) >= 4 and w not in BRANDS and w not in STOP and not w.isdigit()}
    if model_words & desc_words:
        s += 3
    spk = lambda t: {m.replace(" ", "") for m in SPEAKER.findall(t.lower())}
    if spk(cab_text) & spk(c["desc"] + " " + c["name"]):
        s += 1
    return s


def main():
    rows = read_page(sys.argv[1])
    banks = build_list(rows)
    (ROOT / "data" / "factory_cabs.json").write_text(json.dumps({
        "about": "Factory and Legacy cab banks of the Axe-Fx III, FM9 and FM3, by slot number. "
                 "From the Fractal Audio Wiki page 'Cab models' (community maintained).",
        "source": SOURCE, "banks": banks}, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")

    cands = candidates(rows)
    amps_path = ROOT / "data" / "amps.json"
    amps = json.loads(amps_path.read_text(encoding="utf-8"))
    matched = 0
    for amp in amps["amps"]:
        amp.pop("factory_cabs", None)
        scored = sorted(((score(amp, c, cands), i, c) for i, c in enumerate(cands)), key=lambda x: (-x[0], x[1]))
        best = [c for s, _, c in scored if s >= 5][:3]
        if best:
            matched += 1
            amp["factory_cabs"] = [{"bank": c["bank"], "from": c["slots"][0], "to": c["slots"][-1], "name": c["label"],
                                    "about": c["desc"]} for c in best]
    amps_path.write_text(json.dumps(amps, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"{sum(len(b) for b in banks.values())} cabs listed. Factory IRs suggested for {matched} of {len(amps['amps'])} amps.")


if __name__ == "__main__":
    main()
