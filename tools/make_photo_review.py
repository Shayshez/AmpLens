#!/usr/bin/env python3
"""Build tools/photo-review.html: every bundled photo on one page, to find the ones to replace.

Shows each photo with the models that use it, its size in pixels, and flags for small photos
and models with no photo. Mark the ones to replace; the marks stay in the browser.
Run it with "Photo review.command" in the project folder. Needs only Python 3.
"""

import json
import re
import struct
import webbrowser
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "tools" / "photo-review.html"
KINDS = [("amps", "amps.json", "Amps"), ("drives", "drives.json", "Drives"), ("cabs", "cabs.json", "Cabs")]
EXTRA = [("cabs", "speakers.json", "Speakers"), ("cabs", "mics.json", "Mics")]


def name_key(s):
    return re.sub(r"[^A-Z0-9+]", "", (s or "").upper())


def image_size(path):
    """Width and height from the file header (JPEG, PNG, WebP), without any image library."""
    try:
        with open(path, "rb") as f:
            head = f.read(64)
            if head[:8] == b"\x89PNG\r\n\x1a\n":
                return struct.unpack(">II", head[16:24])
            if head[:4] == b"RIFF" and head[8:12] == b"WEBP":
                chunk = head[12:16]
                if chunk == b"VP8 ":
                    w, h = struct.unpack("<HH", head[26:30])
                    return w & 0x3FFF, h & 0x3FFF
                if chunk == b"VP8L":
                    b = head[21:25]
                    w = 1 + (((b[1] & 0x3F) << 8) | b[0])
                    h = 1 + (((b[3] & 0xF) << 10) | (b[2] << 2) | ((b[1] & 0xC0) >> 6))
                    return w, h
                if chunk == b"VP8X":
                    w = 1 + int.from_bytes(head[24:27], "little")
                    h = 1 + int.from_bytes(head[27:30], "little")
                    return w, h
            if head[:2] == b"\xff\xd8":
                f.seek(2)
                while True:
                    m = f.read(2)
                    if len(m) < 2 or m[0] != 0xFF:
                        break
                    if 0xC0 <= m[1] <= 0xCF and m[1] not in (0xC4, 0xC8, 0xCC):
                        f.read(3)
                        h, w = struct.unpack(">HH", f.read(4))
                        return w, h
                    size = struct.unpack(">H", f.read(2))[0]
                    f.seek(size - 2, 1)
    except OSError:
        pass
    return 0, 0


def collect():
    groups = []
    for folder, data_file, label in KINDS:
        img_dir = ROOT / "ui" / "img" / folder
        index = json.loads((img_dir / "index.json").read_text(encoding="utf-8"))
        data = json.loads((ROOT / "data" / data_file).read_text(encoding="utf-8"))["amps"]
        photos, missing = {}, []
        for entry in data:
            keys = [name_key(n) for n in [entry["name"]] + list(entry.get("aliases") or [])]
            file = next((index[k] for k in keys if k in index), None)
            real = entry.get("based_on") or ""
            if file is None:
                if not entry["name"].upper().startswith("FAS"):
                    missing.append({"model": entry["name"], "real": real})
                continue
            p = photos.setdefault(file, {"file": file, "models": [], "real": real})
            p["models"].append(entry["name"])
        for p in photos.values():
            p["w"], p["h"] = image_size(img_dir / p["file"])
            p["src"] = f"../ui/img/{folder}/{p['file']}"
        groups.append({"id": folder, "label": label, "photos": sorted(photos.values(), key=lambda p: p["models"][0]), "missing": missing})
    for folder, list_file, label in EXTRA:
        img_dir = ROOT / "ui" / "img" / folder
        path = img_dir / list_file
        if not path.exists():
            continue
        data = json.loads(path.read_text(encoding="utf-8"))
        photos = {}
        for key, val in data.items():
            file = val if isinstance(val, str) else val.get("photo")
            name = key if isinstance(val, str) else f"{key}: {val.get('name', '')}"
            if not file:
                continue
            p = photos.setdefault(file, {"file": file, "models": [], "real": ""})
            p["models"].append(name)
        for p in photos.values():
            p["w"], p["h"] = image_size(img_dir / p["file"])
            p["src"] = f"../ui/img/{folder}/{p['file']}"
        groups.append({"id": list_file.split(".")[0], "label": label, "photos": sorted(photos.values(), key=lambda p: p["file"]), "missing": []})
    return groups


PAGE = r"""<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>AmpLens photo review</title>
<meta name="claude:search" content="A gallery of every amp, drive, cab, speaker and mic photo bundled with AmpLens, grouped in tabs. Each photo shows the models that use it and its pixel size, with small photos flagged. Search jumps to a model, and marked photos can be copied as a list.">
<style>
:root { --bg:#2a2a2a; --panel:#191919; --cell:#0c0c0c; --line:#3a3a3a; --text:#e6e6e6; --muted:#8c8c8c; --accent:#f2c123; --bad:#e0574a; }
* { box-sizing: border-box; min-width:0; }
body { margin:0; background:var(--bg); color:var(--text); font:14px/1.35 -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif; overflow-x:clip; }
@media (prefers-reduced-motion:reduce){*,*::before,*::after{animation:none!important;transition:none!important}}
header { position:sticky; top:0; z-index:3; background:linear-gradient(#383838,#303030); border-bottom:1px solid #000; padding:8px 12px; display:flex; flex-direction:column; gap:8px; }
.row { display:flex; gap:8px; align-items:center; }
.tabs { display:flex; gap:6px; overflow-x:auto; scrollbar-width:none; flex:1; }
.tabs::-webkit-scrollbar { display:none; }
.tabs button, .btn { flex:none; background:linear-gradient(#3a3a3a,#2c2c2c); color:var(--text); border:1px solid #4f4f4f; border-radius:4px; padding:7px 11px; font:inherit; cursor:pointer; }
.tabs button.on { background:#000; border-color:var(--accent); color:var(--accent); }
form { display:flex; gap:6px; flex:1; }
input[type=search] { flex:1; background:#000; color:var(--text); border:1px solid var(--line); border-radius:4px; padding:8px 10px; font-size:16px; font-family:inherit; }
.hits { color:var(--muted); font-size:12.5px; white-space:nowrap; }
.more { display:flex; flex-wrap:wrap; gap:8px 14px; align-items:center; overflow:hidden; max-height:120px; transition:max-height .2s, opacity .2s; }
header.tucked .more { max-height:0; opacity:0; }
header.tucked { padding-block:6px; gap:6px; }
label { color:var(--muted); display:flex; gap:6px; align-items:center; }
input[type=checkbox] { width:18px; height:18px; }
select { font:inherit; background:#000; color:var(--text); border:1px solid var(--line); border-radius:4px; padding:4px; }
.count { color:var(--muted); margin-left:auto; font-size:12.5px; }
main { padding:12px 12px 90px; }
.grid { display:grid; grid-template-columns:repeat(auto-fill, minmax(min(var(--size, 230px), 42vw), 1fr)); gap:10px; }
.card { background:var(--panel); border:1px solid #111; border-radius:5px; padding:7px; display:flex; flex-direction:column; gap:5px; scroll-margin-top:110px; }
.card.marked { border-color:var(--accent); box-shadow:0 0 0 1px var(--accent) inset; }
.card.hit { animation:flash 1.6s ease-out; }
@keyframes flash { 0%,40% { box-shadow:0 0 0 3px var(--accent); } 100% { box-shadow:none; } }
.well { background:var(--cell); border:1px solid #000; border-radius:3px; aspect-ratio: 16 / 10; display:flex; align-items:center; justify-content:center; overflow:hidden; cursor:zoom-in; }
.well img { max-width:100%; max-height:100%; object-fit:contain; }
.models { font-weight:600; font-size:13px; overflow-wrap:anywhere; }
.real { color:var(--muted); font-size:12px; }
.meta { display:flex; flex-wrap:wrap; gap:4px; align-items:center; font-size:11.5px; color:var(--muted); }
.tag { border:1px solid var(--line); border-radius:2px; padding:0 5px; background:#000; }
.tag.small { color:var(--bad); border-color:var(--bad); }
.tag.mine { color:var(--accent); }
.acts { display:flex; flex-wrap:wrap; gap:4px 12px; font-size:13px; margin-top:auto; }
.acts a { color:var(--accent); text-decoration:none; cursor:pointer; padding:6px 0; }
h2 { font-size:12px; letter-spacing:.1em; text-transform:uppercase; color:var(--muted); margin:22px 0 8px; }
.missing { display:flex; flex-wrap:wrap; gap:6px; }
.missing span { background:#000; border:1px dashed #555; border-radius:2px; padding:5px 8px; scroll-margin-top:110px; }
.missing span.hit { animation:flash 1.6s ease-out; }
.missing a { color:var(--accent); text-decoration:none; margin-left:6px; font-size:12px; }
#back { position:fixed; left:50%; bottom:18px; transform:translateX(-50%); z-index:4; display:none; background:#000; color:var(--accent); border:1px solid var(--accent); border-radius:22px; padding:11px 18px; font:inherit; box-shadow:0 4px 14px rgba(0,0,0,.5); }
#zoom { position:fixed; inset:0; background:rgba(0,0,0,.88); display:none; align-items:center; justify-content:center; z-index:5; cursor:zoom-out; flex-direction:column; gap:8px; padding:10px; }
#zoom img { max-width:96vw; max-height:84vh; background:var(--cell); }
#zoom div { color:var(--muted); text-align:center; }
#sheet { position:fixed; inset:10% 6%; z-index:6; background:#191919; border:1px solid #3a3a3a; border-radius:10px; padding:12px; display:none; flex-direction:column; gap:8px; }
#sheet textarea { flex:1; background:#0c0c0c; color:var(--text); border:1px solid #3a3a3a; font:13px monospace; }
</style></head><body>
<header id="head">
  <div class="row"><div class="tabs" id="tabs"></div></div>
  <div class="row">
    <form id="find"><input type="search" id="q" placeholder="Go to a model" enterkeyhint="search" autocomplete="off"><button class="btn" id="next" type="button" title="Next match">Next</button></form>
    <span class="hits" id="hits"></span>
  </div>
  <div class="more">
    <label><input type="checkbox" id="onlySmall"> Small only (&lt; <span id="limit"></span> px)</label>
    <label><input type="checkbox" id="onlyMarked"> Marked only</label>
    <label>Sort <select id="sort"><option value="name">Name</option><option value="size">Smallest first</option></select></label>
    <label>Size <input type="range" id="size" min="150" max="420" value="230"></label>
    <button class="btn" id="copy">Copy marked list</button>
    <span class="count" id="count"></span>
  </div>
</header>
<main id="main"></main>
<button id="back">Back to where I was</button>
<div id="zoom"><img alt=""><div></div></div>
<div id="sheet"><div>Select all and copy:</div><textarea></textarea><button class="btn">Close</button></div>
<script>
{
const GROUPS = __DATA__;
const SMALL = 450;
const KEY = "amplens-photo-marks";
const marks = new Set((() => { try { return JSON.parse(localStorage.getItem(KEY) || "[]"); } catch (e) { return []; } })());
const save = () => { try { localStorage.setItem(KEY, JSON.stringify([...marks])); } catch (e) {} };
const $ = (id) => document.getElementById(id);
const google = (q) => "https://www.google.com/search?tbm=isch&q=" + encodeURIComponent(q);
let tab = GROUPS[0].id;
let backTo = null;           // {tab, y} to return to after a search jump
let found = [], foundAt = -1, foundFor = "";
let lastY = scrollY;
$("limit").textContent = SMALL;

function tabs() {
  $("tabs").innerHTML = "";
  for (const g of GROUPS) {
    const b = document.createElement("button");
    b.textContent = `${g.label} (${g.photos.length})`;
    b.className = g.id === tab ? "on" : "";
    b.onclick = () => { if (tab !== g.id) { tab = g.id; backTo = null; $("back").style.display = "none"; tabs(); draw(); scrollTo(0, 0); } };
    $("tabs").append(b);
  }
}

function count() {
  const total = GROUPS.reduce((n, x) => n + x.photos.length, 0);
  $("count").textContent = `${document.querySelectorAll(".card").length} shown · ${marks.size} marked · ${total} photos`;
}

function draw() {
  const g = GROUPS.find((x) => x.id === tab);
  let list = g.photos.filter((p) => {
    if ($("onlySmall").checked && Math.max(p.w, p.h) >= SMALL) return false;
    if ($("onlyMarked").checked && !marks.has(g.id + "/" + p.file)) return false;
    return true;
  });
  if ($("sort").value === "size") list = list.slice().sort((a, b) => Math.max(a.w, a.h) - Math.max(b.w, b.h));
  const main = $("main");
  main.innerHTML = "";
  const grid = document.createElement("div");
  grid.className = "grid";
  for (const p of list) {
    const id = g.id + "/" + p.file;
    const c = document.createElement("div");
    c.className = "card" + (marks.has(id) ? " marked" : "");
    c.dataset.text = (p.models.join(" ") + " " + p.real + " " + p.file).toLowerCase();
    const small = Math.max(p.w, p.h) < SMALL;
    c.innerHTML = `<div class="well"><img loading="lazy" src="${p.src}" alt=""></div>
      <div class="models"></div><div class="real"></div>
      <div class="meta"><span class="tag ${small ? "small" : ""}">${p.w}×${p.h}</span>
        ${p.file.startsWith("u_") ? '<span class="tag mine">yours</span>' : ""}<span></span></div>
      <div class="acts"><a class="mark"></a><a class="find" target="_blank" rel="noopener">Find a photo</a></div>`;
    c.querySelector(".models").textContent = p.models.join(", ");
    c.querySelector(".real").textContent = p.real;
    c.querySelector(".meta span:last-child").textContent = p.file;
    const mark = c.querySelector(".mark");
    const label = () => (mark.textContent = marks.has(id) ? "Unmark" : "Mark to replace");
    label();
    mark.onclick = () => {
      marks.has(id) ? marks.delete(id) : marks.add(id);
      save(); label(); c.classList.toggle("marked", marks.has(id)); count();
    };
    c.querySelector(".find").href = google((p.real || p.models[0]).replace(/\(.*?\)/g, "") + " front");
    c.querySelector(".well").onclick = () => {
      $("zoom").querySelector("img").src = p.src;
      $("zoom").querySelector("div").textContent = `${p.models.join(", ")} · ${p.w}×${p.h} · ${p.file}`;
      $("zoom").style.display = "flex";
    };
    grid.append(c);
  }
  main.append(grid);
  if (g.missing.length && !$("onlyMarked").checked && !$("onlySmall").checked) {
    const h = document.createElement("h2");
    h.textContent = `No photo (${g.missing.length})`;
    const box = document.createElement("div");
    box.className = "missing";
    for (const m of g.missing) {
      const s = document.createElement("span");
      s.textContent = m.model;
      s.title = m.real;
      s.dataset.text = (m.model + " " + m.real).toLowerCase();
      const a = document.createElement("a");
      a.textContent = "Find";
      a.target = "_blank";
      a.rel = "noopener";
      a.href = google((m.real || m.model).replace(/\(.*?\)/g, "") + " front");
      s.append(a);
      box.append(s);
    }
    main.append(h, box);
  }
  count();
  foundFor = "";
}

// Search: jump to the match without hiding anything, and close the keyboard.
function matches(q) { return [...document.querySelectorAll("[data-text]")].filter((el) => el.dataset.text.includes(q)); }
function otherTab(q) {
  for (const g of GROUPS) {
    if (g.id === tab) continue;
    if (g.photos.some((p) => (p.models.join(" ") + " " + p.real + " " + p.file).toLowerCase().includes(q))
        || g.missing.some((m) => (m.model + " " + m.real).toLowerCase().includes(q))) return g.id;
  }
  return null;
}
function go(step) {
  const q = $("q").value.trim().toLowerCase();
  $("q").blur();
  if (!q) return;
  if (!backTo) backTo = { tab, y: scrollY };
  if (q !== foundFor) {
    found = matches(q);
    if (!found.length) {
      const t = otherTab(q);
      if (t) { tab = t; tabs(); draw(); found = matches(q); }
    }
    foundFor = q; foundAt = -1;
  }
  if (!found.length) { $("hits").textContent = "No match"; return; }
  foundAt = (foundAt + step + found.length) % found.length;
  const el = found[foundAt];
  el.classList.remove("hit"); void el.offsetWidth; el.classList.add("hit");
  $("head").classList.add("tucked");
  const top = el.getBoundingClientRect().top + scrollY - $("head").offsetHeight - 10;
  lastY = Math.max(0, top);
  scrollTo({ top: lastY, behavior: "smooth" });
  $("hits").textContent = `${foundAt + 1} of ${found.length}`;
  $("back").style.display = "block";
}
$("find").onsubmit = (e) => { e.preventDefault(); go(1); };
$("next").onclick = () => go(1);
$("q").addEventListener("input", () => { foundFor = ""; $("hits").textContent = ""; });
$("back").onclick = () => {
  if (!backTo) return;
  if (backTo.tab !== tab) { tab = backTo.tab; tabs(); draw(); }
  scrollTo(0, backTo.y);
  backTo = null; $("back").style.display = "none"; $("hits").textContent = "";
};

// Tuck the filter row away while scrolling down, bring it back when scrolling up.
addEventListener("scroll", () => {
  const y = scrollY;
  if (Math.abs(y - lastY) < 8) return;
  $("head").classList.toggle("tucked", y > lastY && y > 80);
  lastY = y;
}, { passive: true });

$("zoom").onclick = () => ($("zoom").style.display = "none");
for (const id of ["onlySmall", "onlyMarked", "sort"]) $(id).addEventListener("input", draw);
$("size").addEventListener("input", (e) => document.documentElement.style.setProperty("--size", e.target.value + "px"));
$("sheet").querySelector("button").onclick = () => ($("sheet").style.display = "none");
$("copy").onclick = async () => {
  const lines = [];
  for (const g of GROUPS) for (const p of g.photos) if (marks.has(g.id + "/" + p.file)) lines.push(`${g.label}: ${p.models.join(", ")} (${p.file}, ${p.w}×${p.h})`);
  const text = lines.join("\n");
  try { await navigator.clipboard.writeText(text); }
  catch (e) { const t = $("sheet").querySelector("textarea"); t.value = text; $("sheet").style.display = "flex"; t.select(); return; }
  $("copy").textContent = `Copied ${lines.length}`;
  setTimeout(() => ($("copy").textContent = "Copy marked list"), 1500);
};
tabs();
draw();
}
</script></body></html>
"""


def main():
    groups = collect()
    OUT.write_text(PAGE.replace("__DATA__", json.dumps(groups, ensure_ascii=False)), encoding="utf-8")
    n = sum(len(g["photos"]) for g in groups)
    small = sum(1 for g in groups for p in g["photos"] if max(p["w"], p["h"]) < 450)
    print(f"{n} photos, {small} smaller than 450 px. Opening {OUT.name}")
    webbrowser.open(OUT.as_uri())


if __name__ == "__main__":
    main()
