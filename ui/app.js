// AmpLens window. Talks to the Rust side through Tauri commands and events.
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const $ = (id) => document.getElementById(id);
const nameKey = (s) => (s || "").toUpperCase().replace(/[^A-Z0-9+]/g, "");

let settings = null;
let lastState = null;
let lastStateJson = "";
const logLines = [];

// Optional private packs: ui/img/amps/ and ui/img/drives/ each with index.json
// (model key -> photo file) and notes.json (model key -> notes/tips/videos/links);
// ui/img/amps/fas.jpg is the logo for Fractal's own models.
const packs = {
  amp: { base: "img/amps/", photos: {}, notes: {}, source: "Essential Amplifier Library Guide (Audio Freqs)" },
  drive: { base: "img/drives/", photos: {}, notes: {}, source: "Yek's Guide to the Fractal Audio Drive Models" },
  cab: { base: "img/cabs/", photos: {}, notes: {}, speakers: {}, mics: {}, source: "FAS Cab Guide (Audio Freqs)" },
};
let hasFasLogo = false;
let wikiAmps = { page: "", anchors: {} }; // direct links to each amp's section on the Fractal Wiki

function wikiUrl(kind, model) {
  const id = kind === "amp" && wikiAmps.anchors[nameKey(model)];
  if (!id) return search.wiki(model);
  return wikiAmps.page + "#" + id.replace(/[^A-Za-z0-9_\-.()',:\/!~*+]/g, (c) => encodeURIComponent(c));
}

const userPhotos = new Map(); // model key -> data URL, "none", or null (checked, none)
const expanded = new Set();   // "kind:key" with the More panel open
let hoveredKey = null;        // model under the mouse (paste target)
let selectedKey = null;

// Shown on the card as small facts; the rest goes into More.
const FACTS = {
  amp: [["original_cab", "Cab"], ["power_tubes", "Power"], ["preamp_tubes", "Preamp"]],
  drive: [],
};
const DETAILS = {
  amp: [["dynacab", "DynaCab"], ["controls", "Controls"], ["tonestack", "Tonestack"]],
  drive: [["controls", "Controls"]],
};

const ICONS = {
  amp: '<svg viewBox="0 0 24 24"><path d="M9 7V5.5h6V7"/><rect x="3" y="7" width="18" height="11" rx="2"/><path d="M3 12.5h18"/><circle cx="7" cy="15.3" r=".9"/><circle cx="10.5" cy="15.3" r=".9"/><circle cx="14" cy="15.3" r=".9"/></svg>',
  drive: '<svg viewBox="0 0 24 24"><rect x="6" y="3" width="12" height="18" rx="2.2"/><circle cx="9.5" cy="7.3" r="1.3"/><circle cx="14.5" cy="7.3" r="1.3"/><circle cx="12" cy="15.5" r="2.4"/></svg>',
  cab: '<svg viewBox="0 0 24 24"><rect x="4" y="3" width="16" height="18" rx="2"/><circle cx="12" cy="12" r="5"/><circle cx="12" cy="12" r="1.4"/></svg>',
};

function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

function linkEl(text, onClick, cls = "") {
  const a = el("a", cls, text);
  a.href = "#";
  a.onclick = (e) => { e.preventDefault(); e.stopPropagation(); onClick(); };
  return a;
}

const openUrl = (url) => invoke("open_link", { url });
const search = {
  images: (q) => "https://www.google.com/search?tbm=isch&q=" + encodeURIComponent(q),
  youtube: (q) => "https://www.youtube.com/results?search_query=" + encodeURIComponent(q),
  wiki: (q) => "https://wiki.fractalaudio.com/wiki/index.php?title=Special:Search&go=Go&search=" + encodeURIComponent(q),
  forum: (q) => "https://www.google.com/search?q=" + encodeURIComponent(`site:forum.fractalaudio.com "${q}"`),
};

let toastTimer = null;
function toast(msg) {
  const t = $("toast");
  t.textContent = msg;
  t.classList.remove("hidden");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => t.classList.add("hidden"), 3500);
}

// ---------- photos ----------

const isFas = (model) => /^FAS\b/i.test(model || "");

/** kind: "amp" | "drive" | "cab"; info: catalog entry (may be null) */
function photoFor(kind, model, info) {
  const key = nameKey(model);
  const user = userPhotos.get(key);
  if (user === "none") return null;
  if (user) return { src: user, user: true };
  if (info && info.image) return { src: info.image.startsWith("https://") ? info.image : packs[kind].base + info.image };
  if (kind !== "cab" && isFas(model) && hasFasLogo) return { src: "img/amps/fas.jpg", logo: true };
  const pack = packs[kind];
  const file = pack.photos[key] || (info && pack.photos[nameKey(info.name)]);
  return file ? { src: pack.base + file } : null;
}

async function loadUserPhoto(model) {
  const key = nameKey(model);
  if (!key || userPhotos.has(key)) return;
  userPhotos.set(key, null);
  try {
    const data = await invoke("get_user_photo", { model });
    if (data) {
      userPhotos.set(key, data);
      redraw();
    }
  } catch (_) { /* ignore */ }
}

async function afterPhotoChange(model, promise) {
  try {
    await promise;
    userPhotos.delete(nameKey(model));
    await loadUserPhoto(model);
    redraw();
    toast("Photo saved for " + model);
  } catch (err) {
    toast(String(err));
  }
}

const pastePhoto = (model) => afterPhotoChange(model, invoke("paste_photo", { model }));

async function resetPhoto(model) {
  await invoke("remove_user_photo", { model });
  userPhotos.set(nameKey(model), null);
  redraw();
  toast("Back to the default photo");
}

async function noPhoto(model) {
  await invoke("set_no_photo", { model });
  userPhotos.set(nameKey(model), "none");
  redraw();
}

async function copyPhoto(src, model) {
  const data = src.startsWith("data:") ? Promise.resolve(src) : fetch(src).then((r) => r.blob()).then(readFile);
  return afterPhotoChange(model, data.then((d) => invoke("save_photo_data", { model, data: d })));
}

function readFile(file) {
  return new Promise((resolve, reject) => {
    const r = new FileReader();
    r.onload = () => resolve(r.result);
    r.onerror = reject;
    r.readAsDataURL(file);
  });
}

async function handleDrop(model, dt) {
  const inner = dt.getData("application/x-amplens-photo");
  if (inner) return copyPhoto(inner, model);
  const file = [...(dt.files || [])].find((f) => f.type.startsWith("image/") || /\.(jpe?g|png|webp|gif|avif)$/i.test(f.name));
  if (file) return afterPhotoChange(model, readFile(file).then((data) => invoke("save_photo_data", { model, data })));
  let url = "";
  const html = dt.getData("text/html");
  if (html) {
    const m = html.match(/<img[^>]+src=["']([^"']+)["']/i);
    if (m) url = m[1].replace(/&amp;/g, "&");
  }
  if (!url) url = (dt.getData("text/uri-list") || dt.getData("text/plain") || "").split("\n").find((l) => l && !l.startsWith("#")) || "";
  if (url) return afterPhotoChange(model, invoke("save_photo_url", { model, url: url.trim() }));
  toast("That doesn't look like an image");
}

function makeDropTarget(node, model) {
  node.addEventListener("dragover", (e) => { e.preventDefault(); node.classList.add("drop"); });
  node.addEventListener("dragleave", () => node.classList.remove("drop"));
  node.addEventListener("drop", (e) => {
    e.preventDefault();
    e.stopPropagation();
    node.classList.remove("drop");
    handleDrop(model, e.dataTransfer);
  });
  node.addEventListener("mouseenter", () => { hoveredKey = model; });
}

function photoFrame(kind, model, info, variant = "hero") {
  const key = nameKey(model);
  const photo = photoFor(kind, model, info);
  const frame = el("div", `photo-frame ${variant}` + (photo ? "" : " empty"));
  if (photo) {
    const img = el("img", "photo" + (photo.logo ? " logo" : ""));
    img.src = photo.src;
    img.alt = (info && info.based_on) || model;
    img.draggable = true;
    img.addEventListener("dragstart", (e) => e.dataTransfer.setData("application/x-amplens-photo", img.src));
    img.onerror = () => { img.remove(); frame.classList.add("empty"); };
    frame.append(img);
  } else if (variant === "hero") {
    const hint = el("div", "drop-hint");
    hint.append(el("span", null, "Drop or paste a photo, or "));
    hint.append(linkEl("find one", () => openUrl(search.images(realName(info, model) + (kind === "drive" ? " pedal" : "")))));
    frame.append(hint);
  } else {
    frame.append(el("div", "drop-hint", "+ Photo"));
  }
  const actions = el("div", "photo-actions");
  actions.append(linkEl("Paste", () => pastePhoto(model)));
  if (photo && variant === "hero") actions.append(linkEl("No photo", () => noPhoto(model)));
  if (userPhotos.get(key)) actions.append(linkEl("Reset", () => resetPhoto(model)));
  frame.append(actions);
  makeDropTarget(frame, model);
  return frame;
}

// ---------- More panel ----------

function realName(info, model) {
  return ((info && info.based_on) || model || "").split(",")[0].replace(/[‘’'"]/g, "").trim();
}

function morePanel(kind, model, info, mic) {
  const box = el("div", "more");
  if (info) {
    const dl = el("dl");
    for (const [k, label] of DETAILS[kind] || []) {
      if (info[k]) dl.append(el("dt", null, label), el("dd", null, info[k]));
    }
    if (dl.children.length) box.append(dl);
  }
  const pack = packs[kind];
  const n = pack.notes[nameKey(model)] || (info && pack.notes[nameKey(info.name)]);
  const section = (title, items) => {
    if (!items || !items.length) return;
    box.append(el("h4", null, title));
    const ul = el("ul");
    for (const t of items) ul.append(el("li", null, t));
    box.append(ul);
  };
  const linkList = (title, items) => {
    if (!items || !items.length) return;
    box.append(el("h4", null, title));
    const ul = el("ul", "link-list");
    for (const l of items) {
      if (!l.url || !/^https:\/\//.test(l.url)) continue;
      const li = el("li");
      li.append(linkEl(l.title || l.url, () => openUrl(l.url)));
      ul.append(li);
    }
    box.append(ul);
  };
  if (kind === "cab" && info && info.used_with) section("Paired in the guide with", [info.used_with]);
  const micInfo = kind === "cab" && mic && packs.cab.mics[mic];
  if (micInfo) {
    section(`Mic: ${micInfo.name} (${mic})`, micInfo.notes);
    box.append(el("div", "source", "From " + packs.cab.source));
  }
  if (n) {
    if (n.family) box.append(el("div", "source", "Guide section: " + n.family));
    section(kind === "drive" ? "Description" : "Notes", n.notes);
    section(kind === "drive" ? "Yek's tip" : "Tips", n.tips);
    for (const r of n.see || []) {
      section(r.name + ": notes", r.notes);
      section(r.name + ": tips", r.tips);
    }
    linkList("Videos", n.videos);
    linkList("Links", n.links);
    box.append(el("div", "source", "From " + pack.source));
  }
  const real = realName(info, model);
  const links = el("div", "links");
  links.append(
    linkEl("Fractal Wiki", () => openUrl(wikiUrl(kind, model)), "pill"),
    linkEl("Forum", () => openUrl(search.forum(model)), "pill"),
    linkEl("Videos", () =>
      openUrl(search.youtube(real + (kind === "amp" ? " amp demo" : kind === "drive" ? " pedal demo" : " cab"))), "pill"),
    linkEl("Photos", () => openUrl(search.images(real)), "pill"),
  );
  box.append(links);
  return box;
}

function moreToggle(card, kind, model, info, mic) {
  const id = kind + ":" + nameKey(model);
  const open = expanded.has(id);
  card.append(linkEl(open ? "Less" : "More", () => {
    open ? expanded.delete(id) : expanded.add(id);
    redraw();
  }, "more-toggle" + (open ? " open" : "")));
  if (open) card.append(morePanel(kind, model, info, mic));
}

// ---------- cards ----------

function cardHead(slot, card) {
  const head = el("div", "card-head");
  const left = el("div", "card-label");
  left.append(el("span", "slot", slot.label));
  if (slot.channel && slot.present !== false) left.append(el("span", "chan", slot.channel));
  head.append(left);
  if (slot.present === false) {
    card.classList.add("absent");
    head.append(el("span", "flag", "not in this preset"));
  } else if (slot.bypassed) {
    card.classList.add("bypassed");
    head.append(el("span", "flag pill-flag", "Bypassed"));
  } else if (slot.kind === "cab" && slot.mode) {
    head.append(el("span", "flag", slot.mode === "LEGACY" ? "Legacy IR" : "DynaCab"));
  }
  card.append(head);
}

function titleBlock(kind, model, info) {
  const box = el("div", "title");
  if (info) {
    box.append(el("div", "real", info.based_on || model));
    const sub = el("div", "model", model);
    if (kind === "amp") sub.append(linkEl("Wiki", () => openUrl(wikiUrl(kind, model)), "wiki-link"));
    if (info.derived) {
      const t = el("span", "tag", "unverified");
      t.title = "Worked out from the model name, not yet checked against a source";
      sub.append(t);
    }
    box.append(sub);
  } else {
    box.append(el("div", "real", model));
    box.append(el("div", "model", `Not in the database yet (${kind}s.user.json)`));
  }
  return box;
}

function renderModelCard(slot) {
  const kind = slot.kind;
  const card = el("div", "card kind-" + kind);
  cardHead(slot, card);
  if (slot.present === false) return card;
  if (!slot.model) {
    card.append(el("div", "waiting", "Waiting for the unit..."));
    return card;
  }
  loadUserPhoto(slot.model);
  const info = slot.info;
  card.append(photoFrame(kind, slot.model, info, "hero"));
  card.append(titleBlock(kind, slot.model, info));
  if (info) {
    const facts = el("div", "facts");
    for (const [k, label] of FACTS[kind] || []) {
      if (!info[k]) continue;
      const f = el("div", "fact");
      f.append(el("span", null, label), document.createTextNode(info[k]));
      facts.append(f);
    }
    if (facts.children.length) card.append(facts);
  }
  moreToggle(card, kind, slot.model, info);
  makeDropTarget(card, slot.model);
  return card;
}

async function refreshModels() {
  await invoke("refresh_models");
  toast("Reading the models from the unit...");
}

function miniPhoto(src, label) {
  const m = el("span", "mini");
  const img = el("img");
  img.src = src;
  img.onerror = () => img.remove();
  m.append(img, document.createTextNode(label));
  return m;
}

function renderCabCard(slot) {
  const card = el("div", "card kind-cab");
  cardHead(slot, card);
  if (slot.present === false) return card;
  if (slot.mode === "LEGACY") {
    card.append(el("div", "waiting", "Legacy IR mode: the unit doesn't send IR names."));
    return card;
  }
  const parts = (slot.parts || []).filter((p) => p.model);
  if (!parts.length) {
    card.append(el("div", "waiting", "Waiting for the unit..."));
    return card;
  }
  parts.forEach((p, i) => {
    loadUserPhoto(p.model);
    const part = el("div", "cab-part");
    const row = el("div", "cab-row");
    row.append(photoFrame("cab", p.model, p.info, "thumb"));
    const text = el("div", "cab-text");
    if (parts.length > 1) text.append(el("div", "cab-slot", "Slot " + (i + 1)));
    text.append(el("div", "real", p.model));
    if (p.info && p.info.based_on) text.append(el("div", "cab-desc", p.info.based_on));
    const media = el("div", "cab-media");
    const spk = packs.cab.speakers[nameKey(p.model)];
    if (spk) media.append(miniPhoto("img/cabs/" + spk, "Speaker"));
    const micInfo = p.mic && packs.cab.mics[p.mic];
    if (micInfo && micInfo.photo) media.append(miniPhoto("img/cabs/" + micInfo.photo, micInfo.name));
    else if (p.mic) media.append(el("span", "mini", p.mic));
    if (media.children.length) text.append(media);
    row.append(text);
    part.append(row);
    moreToggle(part, "cab", p.model, p.info, p.mic);
    makeDropTarget(part, p.model);
    card.append(part);
  });
  return card;
}

function renderChips(state) {
  const box = $("chips");
  box.replaceChildren();
  const slots = state.slots || [];
  box.classList.toggle("hidden", slots.length === 0);
  for (const kind of ["amp", "drive", "cab"]) {
    const group = slots.filter((s) => s.kind === kind);
    if (!group.length) continue;
    const g = el("div", "tgroup kind-" + kind);
    const icon = el("span", "ticon");
    icon.innerHTML = ICONS[kind];
    icon.title = kind === "amp" ? "Amps" : kind === "drive" ? "Drives" : "Cabs";
    g.append(icon);
    group.forEach((s, i) => {
      const on = settings && settings.show.includes(s.id);
      const b = el("button", "tnum" + (on ? " on" : "") + (s.present === false ? " absent" : ""), String(i + 1));
      b.title = `${s.label}: ` + (s.present === false ? "not in this preset" : on ? "click to hide" : "click to show");
      b.onclick = async () => {
        const show = new Set(settings.show);
        on ? show.delete(s.id) : show.add(s.id);
        settings.show = slots.map((x) => x.id).filter((id) => show.has(id));
        await invoke("set_settings", { settings });
        render(lastState);
      };
      g.append(b);
    });
    box.append(g);
  }
}

function render(state) {
  if (!state) return;
  lastState = state;
  const dot = $("dot");
  dot.className = "dot" + (state.connected ? " on" : state.demo ? " demo" : "");
  $("device").textContent = state.connected ? state.device || "Connected" : state.demo ? "Demo" : "No unit connected";
  $("preset").textContent = state.preset || (state.connected ? state.port || "" : "");
  $("message").textContent = state.message || "";
  renderChips(state);

  const main = $("amps");
  const scroll = main.scrollTop;
  main.replaceChildren();
  const shown = (state.slots || []).filter((s) => settings && settings.show.includes(s.id));
  if (!state.slots || state.slots.length === 0) {
    main.append(el("div", "empty", state.connected ? "Waiting for the unit..." : "Connect your FM9, FM3 or Axe-Fx III over USB."));
    return;
  }
  if (!shown.length) {
    main.append(el("div", "empty", "Pick what to show with the buttons above."));
    return;
  }
  for (const s of shown) main.append(s.kind === "cab" ? renderCabCard(s) : renderModelCard(s));
  main.scrollTop = scroll;
}

function redraw() {
  if (lastState) render(lastState);
  if (galleryOpen) renderGallery();
}

function onState(state) {
  // The unit is asked every second; only redraw when something changed.
  const json = JSON.stringify(state);
  if (json === lastStateJson) return;
  lastStateJson = json;
  render(state);
}

function pasteTargetModel() {
  if (galleryOpen) return galleryHover;
  if (hoveredKey) return hoveredKey;
  const slots = ((lastState && lastState.slots) || []).filter((s) => settings.show.includes(s.id) && s.present !== false);
  for (const s of slots) {
    if (s.model) return s.model;
    const p = (s.parts || []).find((x) => x.model);
    if (p) return p.model;
  }
  return null;
}

// ---------- photo manager ----------

const models = {};
let galleryOpen = false;
let galleryHover = null;
let galleryKind = "amp";

async function openGallery() {
  galleryOpen = true;
  $("gallery").classList.remove("hidden");
  $("amps").classList.add("hidden");
  $("chips").classList.add("hidden");
  await switchGallery(galleryKind);
  $("g-search").focus();
}

async function switchGallery(kind) {
  galleryKind = kind;
  for (const b of document.querySelectorAll(".g-tab")) b.classList.toggle("on", b.dataset.kind === kind);
  if (!models[kind]) models[kind] = await invoke("get_models", { kind });
  const keys = new Set(await invoke("list_user_photos"));
  for (const m of models[kind]) {
    const k = nameKey(m.model);
    if (keys.has(k) && !userPhotos.get(k)) {
      userPhotos.delete(k);
      await loadUserPhoto(m.model);
    }
  }
  renderGallery();
}

function closeGallery() {
  galleryOpen = false;
  $("gallery").classList.add("hidden");
  $("amps").classList.remove("hidden");
  redraw();
}

function renderGallery() {
  const list = $("g-list");
  const scroll = list.scrollTop;
  const q = $("g-search").value.trim().toLowerCase();
  list.replaceChildren();
  for (const m of models[galleryKind] || []) {
    const sub = m.based_on || (m.used_with ? "Paired with: " + m.used_with : "");
    if (q && !(m.model.toLowerCase().includes(q) || sub.toLowerCase().includes(q))) continue;
    const info = { name: m.entry, based_on: m.based_on };
    const key = nameKey(m.model);
    const photo = photoFor(galleryKind, m.model, info);
    const row = el("div", "g-row");
    const thumb = el("div", "g-thumb");
    if (photo) {
      const img = el("img", photo.logo ? "logo" : "");
      img.src = photo.src;
      img.loading = "lazy";
      img.draggable = true;
      img.addEventListener("dragstart", (e) => {
        e.dataTransfer.setData("application/x-amplens-photo", img.src);
        e.dataTransfer.effectAllowed = "copy";
      });
      thumb.append(img);
    }
    const text = el("div", "g-text");
    text.append(el("div", "g-model", m.model));
    text.append(el("div", "g-real", sub || (galleryKind === "cab" ? "" : "not in the database")));
    const acts = el("div", "g-acts");
    // Image search for the real amp / pedal / cab (falls back to the model name)
    const real = realName({ based_on: m.based_on }, m.model);
    const extra = galleryKind === "drive" ? " pedal" : galleryKind === "cab" ? " cab" : " amp";
    acts.append(linkEl("Google", () => openUrl(search.images(m.based_on ? real : m.model + extra))));
    acts.append(linkEl("Copy", async () => {
      const text = m.based_on || m.model;
      try {
        await invoke("copy_text", { text });
        toast("Copied: " + text);
      } catch (err) {
        toast(String(err));
      }
    }));
    acts.append(linkEl("Paste", () => pastePhoto(m.model)));
    if (photo) acts.append(linkEl("None", () => noPhoto(m.model)));
    if (userPhotos.get(key)) {
      acts.append(linkEl("Reset", () => resetPhoto(m.model)));
      row.classList.add("mine");
    }
    text.append(acts);
    row.append(thumb, text);
    row.addEventListener("mouseenter", () => { galleryHover = m.model; });
    row.addEventListener("dragover", (e) => { e.preventDefault(); row.classList.add("drop"); });
    row.addEventListener("dragleave", () => row.classList.remove("drop"));
    row.addEventListener("drop", (e) => {
      e.preventDefault();
      row.classList.remove("drop");
      handleDrop(m.model, e.dataTransfer);
    });
    list.append(row);
  }
  list.scrollTop = scroll;
}

// ---------- log & settings ----------

function addLog(line) {
  logLines.push(`${line.dir === "out" ? "->" : "<-"} ${line.hex}${line.text ? "   " + line.text : ""}`);
  if (logLines.length > 400) logLines.splice(0, logLines.length - 400);
  const pre = $("log-lines");
  pre.textContent = logLines.join("\n");
  pre.scrollTop = pre.scrollHeight;
}

async function openSettings() {
  settings = await invoke("get_settings");
  const ports = await invoke("list_ports");
  const sel = $("s-port");
  sel.replaceChildren(new Option("Auto-detect", ""));
  for (const p of ports) sel.append(new Option(p, p));
  if (settings.port_filter && !ports.includes(settings.port_filter)) {
    sel.append(new Option(settings.port_filter + " (not found)", settings.port_filter));
  }
  sel.value = settings.port_filter || "";
  $("s-poll").checked = settings.poll;
  $("s-status").value = String(settings.status_ms || 1000);
  $("s-top").checked = settings.always_on_top;
  $("s-log").checked = settings.log;
  $("s-demo").checked = settings.demo;
  $("settings").classList.remove("hidden");
}

async function saveSettings() {
  settings = {
    ...settings,
    poll: $("s-poll").checked,
    status_ms: parseInt($("s-status").value, 10),
    port_filter: $("s-port").value,
    always_on_top: $("s-top").checked,
    log: $("s-log").checked,
    demo: $("s-demo").checked,
  };
  await invoke("set_settings", { settings });
  $("log").classList.toggle("hidden", !settings.log);
}

async function fetchJson(url) {
  try {
    const r = await fetch(url);
    return r.ok ? await r.json() : {};
  } catch (_) {
    return {};
  }
}

async function loadPacks() {
  for (const kind of ["amp", "drive", "cab"]) {
    packs[kind].photos = await fetchJson(packs[kind].base + "index.json");
    packs[kind].notes = await fetchJson(packs[kind].base + "notes.json");
  }
  const w = await fetchJson("wiki_amps.json");
  if (w && w.anchors) wikiAmps = w;
  packs.cab.speakers = await fetchJson("img/cabs/speakers.json");
  packs.cab.mics = await fetchJson("img/cabs/mics.json");
  hasFasLogo = await new Promise((res) => {
    const img = new Image();
    img.onload = () => res(true);
    img.onerror = () => res(false);
    img.src = "img/amps/fas.jpg";
  });
}

async function init() {
  $("gear").onclick = openSettings;
  $("refresh-btn").onclick = refreshModels;
  $("photos-btn").onclick = () => (galleryOpen ? closeGallery() : openGallery());
  $("g-close").onclick = closeGallery;
  $("g-search").addEventListener("input", renderGallery);
  for (const b of document.querySelectorAll(".g-tab")) b.onclick = () => switchGallery(b.dataset.kind);
  $("s-close").onclick = () => $("settings").classList.add("hidden");
  for (const id of ["s-poll", "s-status", "s-port", "s-top", "s-log", "s-demo"]) {
    $(id).addEventListener("change", saveSettings);
  }
  $("s-folder").onclick = () => invoke("open_data_folder");
  $("credit").onclick = (e) => { e.preventDefault(); openUrl("https://synthesis.guru"); };
  $("log-clear").onclick = () => { logLines.length = 0; $("log-lines").textContent = ""; };
  $("log-copy").onclick = () => navigator.clipboard.writeText(logLines.join("\n"));
  $("amps").addEventListener("mouseleave", () => { hoveredKey = null; });

  window.addEventListener("dragover", (e) => e.preventDefault());
  window.addEventListener("drop", (e) => e.preventDefault());

  // Paste (Cmd+V / Ctrl+V) puts the clipboard image on the model under the mouse.
  let lastPaste = 0;
  const doPaste = (e) => {
    if (document.activeElement && document.activeElement.tagName === "INPUT") return;
    if (Date.now() - lastPaste < 500) return;
    const model = pasteTargetModel();
    if (!model) return;
    lastPaste = Date.now();
    const item = e && e.clipboardData && [...e.clipboardData.items].find((i) => i.type.startsWith("image/"));
    if (item) {
      e.preventDefault();
      afterPhotoChange(model, readFile(item.getAsFile()).then((data) => invoke("save_photo_data", { model, data })));
    } else {
      pastePhoto(model);
    }
  };
  document.addEventListener("paste", doPaste);
  document.addEventListener("keydown", (e) => {
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "v") setTimeout(() => doPaste(null), 60);
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "r") { e.preventDefault(); refreshModels(); }
  });

  await loadPacks();
  settings = await invoke("get_settings");
  if (!Array.isArray(settings.show)) settings.show = ["amp1", "amp2", "drive1", "drive2", "cab1"];
  await listen("state", (e) => onState(e.payload));
  await listen("midi-log", (e) => addLog(e.payload));
  $("log").classList.toggle("hidden", !settings.log);
  onState(await invoke("get_state"));
}

init();
