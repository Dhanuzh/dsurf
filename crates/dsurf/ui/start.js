// dsurf Start page: shown for a new tab (Settings › Look and Feel).
// Widgets (Today, Notes, Recent, Focus & Work) can be hidden and reordered;
// the layout is kept in localStorage.
"use strict";

const W = new URLSearchParams(location.search).get("w");
const $ = (id) => document.getElementById(id);
const ic = (n, c) => dsurfIcons.ic(n, c);
let D = null;

function api(cmd, args = {}) {
  fetch(`/api?w=${W}&c=${encodeURIComponent(JSON.stringify({ cmd, ...args }))}`).catch(() => {});
}
function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}
function host(u) { try { return new URL(u).hostname.replace(/^www\./, ""); } catch { return ""; } }
const refresh = () => setTimeout(() => api("start_ready"), 150);

// ---------------------------------------------------------------- header
function clock() {
  const now = new Date();
  const h = now.getHours();
  const part = h < 5 ? "Good night" : h < 12 ? "Good morning" : h < 18 ? "Good afternoon" : "Good evening";
  $("greet").textContent = part;
  const time = now.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });
  const date = now.toLocaleDateString(undefined, { weekday: "long", month: "long", day: "numeric" });
  $("when").textContent = D && D.space ? `${date} · ${time} · ${D.space}` : `${date} · ${time}`;
  // The sky layout's line: the time, its period small, then the date.
  const parts = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" }).formatToParts(now);
  const tEl = $("sky-time");
  tEl.replaceChildren();
  for (const p of parts) {
    if (p.type === "dayPeriod") { const s = el("span", "period", p.value); tEl.append(s); }
    else tEl.append(document.createTextNode(p.value));
  }
  tEl.dateTime = now.toISOString();
  $("sky-date").textContent = now.toLocaleDateString(undefined, { weekday: "long", month: "long", day: "numeric" });
}
clock();
setInterval(clock, 1000 * 15);

// Typing hands off to the command bar, which has suggestions.
$("q").addEventListener("input", () => {
  const t = $("q").value;
  if (!t) return;
  $("q").value = "";
  api("start_search", { text: t });
});
$("search").onsubmit = (e) => {
  e.preventDefault();
  const t = $("q").value.trim();
  if (!t) return;
  api("navigate", { text: t, new_tab: true });
  api("dock_close");
};

// Quick actions: each runs a real dsurf command.
const CHIPS = [
  ["sparkle", "Ask the agent", () => api("toggle_agent")],
  ["tree-structure", "Research a topic", () => api("open_work")],
  ["note-pencil", "New note", () => api("open_hub", { pane: "notes" })],
  ["list-checks", "Tasks", () => api("open_tasks")],
];
$("chips").replaceChildren(...CHIPS.map(([i, label, run]) => {
  const b = el("button", "chip");
  b.append(ic(i, "sm"), el("span", "", label));
  b.onclick = run;
  return b;
}));

// ---------------------------------------------------------------- layout
const WIDGETS = { today: "Today", notes: "Notes", recent: "Recent", focus: "Focus & Work" };
function layout() {
  let l = null;
  try { l = JSON.parse(localStorage.getItem("dsurf.start.layout") || "null"); } catch { l = null; }
  const order = (l && Array.isArray(l.order) ? l.order : []).filter((k) => k in WIDGETS);
  for (const k of Object.keys(WIDGETS)) if (!order.includes(k)) order.push(k);
  return { order, hidden: (l && Array.isArray(l.hidden) ? l.hidden : []).filter((k) => k in WIDGETS), tiles: !(l && l.tiles === false),
    // The dashboard by default; "Calm" (only the time and three chips) is
    // a choice under Customize.
    style: l && l.style === "sky" ? "sky" : "dashboard" };
}
function saveLayout(l) {
  localStorage.setItem("dsurf.start.layout", JSON.stringify(l));
  render();
  renderCustom();
}

// ---------------------------------------------------------------- background
// Space colour (default), a preset gradient, or your own picture (scaled
// down and kept in this browser's storage; nothing is uploaded).
const BGS = {
  sky: ["Sky", ""],
  space: ["Space colour", ""],
  aurora: ["Aurora", "radial-gradient(60% 55% at 12% 0%, rgba(110, 80, 230, .75), transparent 70%), radial-gradient(50% 50% at 92% 8%, rgba(20, 170, 170, .6), transparent 70%), radial-gradient(70% 60% at 50% 105%, rgba(200, 70, 130, .45), transparent 70%), #0d0f1c"],
  dusk: ["Dusk", "linear-gradient(160deg, #2a1b3d 0%, #44318d 45%, #e98074 100%)"],
  ocean: ["Ocean", "linear-gradient(165deg, #0b2545 0%, #13315c 50%, #1b6b8f 100%)"],
  forest: ["Forest", "linear-gradient(160deg, #0f2419 0%, #1d4430 55%, #4f7942 100%)"],
  paper: ["Paper", "linear-gradient(180deg, #f6f1e7, #ece4d4)"],
};
function bg() {
  let b = null;
  try { b = JSON.parse(localStorage.getItem("dsurf.start.bg") || "null"); } catch { b = null; }
  return { kind: "sky", dim: 0.35, ...(b || {}) };
}
function saveBg(b) {
  try { localStorage.setItem("dsurf.start.bg", JSON.stringify(b)); }
  catch { alert("That picture is too large to keep. Try a smaller one."); return; }
  applyBg();
  renderCustom();
}
function applyBg() {
  const b = bg();
  const layer = $("start-bg");
  const img = b.kind === "image" && b.image;
  const css = img ? `url(${b.image}) center / cover no-repeat` : (BGS[b.kind] || BGS.sky)[1];
  layer.style.background = css;
  layer.hidden = !css;
  const sky = !img && (b.kind === "sky" || !BGS[b.kind]);
  $("sky-stage").hidden = !sky;
  document.body.classList.toggle("sky-bg", sky);
  if (sky) drawSky();
  $("start-dim").style.opacity = img ? String(b.dim) : "0";
  // Light text on pictures and dark presets.
  document.body.classList.toggle("on-picture", !!img || ["aurora", "dusk", "ocean", "forest"].includes(b.kind));
}
function pickImage() {
  const input = el("input");
  input.type = "file";
  input.accept = "image/*";
  input.onchange = () => {
    const f = input.files && input.files[0];
    if (!f) return;
    const im = new Image();
    im.onload = () => {
      const scale = Math.min(1, 2200 / Math.max(im.width, im.height));
      const c = document.createElement("canvas");
      c.width = Math.round(im.width * scale);
      c.height = Math.round(im.height * scale);
      c.getContext("2d").drawImage(im, 0, 0, c.width, c.height);
      URL.revokeObjectURL(im.src);
      saveBg({ ...bg(), kind: "image", image: c.toDataURL("image/jpeg", 0.84) });
    };
    im.src = URL.createObjectURL(f);
  };
  input.click();
}

function renderCustom() {
  const box = $("custom");
  const l = layout();
  const b = bg();
  const rows = [el("div", "cust-h", "Background")];
  const sw = el("div", "bg-swatches");
  for (const [k, [name, css]] of Object.entries(BGS)) {
    const s = el("button", "bg-sw" + (b.kind === k ? " on" : ""));
    s.title = name;
    s.setAttribute("aria-label", name);
    s.setAttribute("aria-pressed", String(b.kind === k));
    s.style.background = k === "sky" ? "url(sky-day.avif) center 30% / cover" : css || "var(--space-gradient), var(--bg)";
    s.onclick = () => saveBg({ ...b, kind: k });
    sw.append(s);
  }
  const pic = el("button", "bg-sw pic" + (b.kind === "image" ? " on" : ""));
  pic.title = b.image ? "Your picture (click to choose another)" : "Choose a picture";
  pic.setAttribute("aria-label", pic.title);
  if (b.image) pic.style.background = `url(${b.image}) center / cover`;
  else pic.append(ic("image-square", "sm"));
  pic.onclick = () => (b.image && b.kind !== "image" ? saveBg({ ...b, kind: "image" }) : pickImage());
  sw.append(pic);
  rows.push(sw);
  if (b.kind === "image") {
    const dim = el("label", "cust-row");
    const r = el("input", "range");
    r.type = "range";
    r.min = "0"; r.max = "0.8"; r.step = "0.05";
    r.value = String(b.dim);
    r.setAttribute("aria-label", "Dim the picture");
    r.oninput = () => { $("start-dim").style.opacity = r.value; };
    r.onchange = () => saveBg({ ...bg(), dim: Number(r.value) });
    dim.append(el("span", "", "Dim"), r);
    const other = el("button", "link-btn", "Choose another picture");
    other.onclick = pickImage;
    const rm = el("button", "link-btn", "Remove picture");
    rm.onclick = () => saveBg({ kind: "space", dim: b.dim });
    rows.push(dim, other, rm);
  }
  rows.push(el("div", "cust-h sep", "Start page"));
  const style = el("div", "seg wide");
  for (const [v, name] of [["sky", "Calm"], ["dashboard", "Dashboard"]]) {
    const b2 = el("button", "", name);
    b2.setAttribute("aria-pressed", String(l.style === v));
    b2.title = v === "sky" ? "The name, the time and the day's figures" : "Greeting, quick actions, frequent sites and widgets";
    b2.onclick = () => saveLayout({ ...l, style: v });
    style.append(b2);
  }
  rows.push(style);
  const tiles = el("label", "cust-row");
  const tcb = el("input");
  tcb.type = "checkbox";
  tcb.checked = l.tiles;
  tcb.onchange = () => saveLayout({ ...l, tiles: tcb.checked });
  tiles.append(tcb, el("span", "grow", "Frequent sites"));
  if (l.style === "dashboard") rows.push(tiles);
  if (l.style === "dashboard") l.order.forEach((k, i) => {
    const r = el("div", "cust-row");
    // Drag the handle to reorder (the arrows do the same from the keyboard).
    r.draggable = true;
    r.ondragstart = (e) => { e.dataTransfer.setData("text/plain", k); r.classList.add("dragging"); };
    r.ondragend = () => r.classList.remove("dragging");
    r.ondragover = (e) => { e.preventDefault(); r.classList.add("drop"); };
    r.ondragleave = () => r.classList.remove("drop");
    r.ondrop = (e) => {
      e.preventDefault();
      r.classList.remove("drop");
      const from = e.dataTransfer.getData("text/plain");
      if (!from || from === k) return;
      const o = l.order.filter((x) => x !== from);
      o.splice(o.indexOf(k), 0, from);
      saveLayout({ ...l, order: o });
    };
    const grip = el("span", "grip");
    grip.append(ic("dots-six-vertical", "sm"));
    r.append(grip);
    const lab = el("label", "grow");
    const cb = el("input");
    cb.type = "checkbox";
    cb.checked = !l.hidden.includes(k);
    cb.onchange = () => saveLayout({ ...l, hidden: cb.checked ? l.hidden.filter((h) => h !== k) : [...l.hidden, k] });
    lab.append(cb, el("span", "", WIDGETS[k]));
    const move = (d) => {
      const o = [...l.order];
      const j = i + d;
      if (j < 0 || j >= o.length) return;
      [o[i], o[j]] = [o[j], o[i]];
      saveLayout({ ...l, order: o });
    };
    const up = el("button", "icon-btn sm");
    up.append(ic("caret-up", "sm"));
    up.title = `Move ${WIDGETS[k]} up`;
    up.setAttribute("aria-label", up.title);
    up.disabled = i === 0;
    up.onclick = () => move(-1);
    const down = el("button", "icon-btn sm");
    down.append(ic("caret-down", "sm"));
    down.title = `Move ${WIDGETS[k]} down`;
    down.setAttribute("aria-label", down.title);
    down.disabled = i === l.order.length - 1;
    down.onclick = () => move(1);
    r.append(lab, up, down);
    rows.push(r);
  });
  const reset = el("button", "link-btn", "Reset layout");
  reset.onclick = () => { localStorage.removeItem("dsurf.start.layout"); localStorage.removeItem("dsurf.start.bg"); applyBg(); render(); renderCustom(); };
  rows.push(reset);
  box.replaceChildren(...rows);
}
$("customize").onclick = () => {
  const box = $("custom");
  box.hidden = !box.hidden;
  $("customize").setAttribute("aria-expanded", String(!box.hidden));
  if (!box.hidden) renderCustom();
};

// ---------------------------------------------------------------- widgets
function favicon(url) {
  const f = el("span", "tfav");
  const img = el("img");
  img.alt = "";
  try { img.src = new URL(url).origin + "/favicon.ico"; } catch { /* not a URL */ }
  img.onerror = () => {
    img.remove();
    const h = host(url);
    let n = 0;
    for (const c of h) n = (n * 31 + c.charCodeAt(0)) >>> 0;
    f.textContent = (h[0] || "•").toUpperCase();
    f.style.background = `hsl(${n % 360} 45% 44%)`;
    f.style.color = "#fff";
  };
  f.append(img);
  return f;
}
const openUrl = (url) => { api("navigate", { text: url, new_tab: true }); api("dock_close"); };

function card(key, iconName, title, action) {
  const c = el("section", "scard w-" + key);
  c.setAttribute("aria-label", title);
  const head = el("div", "sh");
  head.append(ic(iconName, "sm"), el("span", "", title), el("span", "grow"));
  if (action) {
    const b = el("button", "link-btn", action[0]);
    b.onclick = action[1];
    head.append(b);
  }
  c.append(head);
  return c;
}

function today() {
  const now = Math.floor(Date.now() / 1000);
  const end = Math.floor(new Date(new Date().setHours(23, 59, 59)).getTime() / 1000);
  const list = D.tasks.filter((t) => t.due && t.due <= end).sort((a, b) => a.due - b.due);
  const c = card("today", "check-square", "Today", ["All tasks", () => api("open_tasks")]);
  const add = el("form", "start-add");
  const inp = el("input", "input");
  inp.placeholder = "Add a task… e.g. send report at 4pm";
  inp.setAttribute("aria-label", "Add a task");
  add.append(inp);
  add.onsubmit = (e) => {
    e.preventDefault();
    if (!inp.value.trim()) return;
    const r = dsurfWhen.parse(inp.value);
    api("task_add", { text: r.text, due: r.due || Math.floor(new Date(new Date().setHours(18, 0, 0, 0)).getTime() / 1000) });
    inp.value = "";
    refresh();
  };
  c.append(add);
  if (!list.length) c.append(el("div", "empty", "Nothing due today."));
  for (const t of list.slice(0, 6)) {
    const r = el("label", "stask" + (t.due < now ? " late" : ""));
    const cb = el("input");
    cb.type = "checkbox";
    cb.onchange = () => { api("task_toggle", { id: t.id }); r.classList.add("done"); };
    r.append(cb, el("span", "t", t.text), el("span", "d", dsurfWhen.label(t.due)));
    c.append(r);
  }
  return c;
}

function notes() {
  const c = card("notes", "note-pencil", "Notes", ["All notes", () => api("open_notes")]);
  const add = el("form", "start-add");
  const inp = el("input", "input");
  inp.placeholder = "Quick note…";
  inp.setAttribute("aria-label", "Quick note");
  add.append(inp);
  add.onsubmit = (e) => {
    e.preventDefault();
    const text = inp.value.trim();
    if (!text) return;
    api("note_save", { name: "Untitled", text: text + "\n" });
    inp.value = "";
    refresh();
  };
  c.append(add);
  const list = D.notes || [];
  if (!list.length) c.append(el("div", "empty", "Notes you write stay on this computer."));
  for (const n of list) {
    const b = el("button", "srow");
    const body = el("span", "srow-body");
    body.append(el("span", "t", n.name), el("span", "sub", n.preview || "Empty note"));
    b.append(ic("notepad", "sm"), body);
    b.onclick = () => api("open_notes", { name: n.name });
    c.append(b);
  }
  return c;
}

function recent() {
  const c = card("recent", "clock-counter-clockwise", "Recent", ["History", () => api("show_history")]);
  const list = D.recent || [];
  if (!list.length) c.append(el("div", "empty", "Pages you visit show up here."));
  for (const v of list) {
    const b = el("button", "srow");
    const body = el("span", "srow-body");
    body.append(el("span", "t", v.title || host(v.url)), el("span", "sub", host(v.url)));
    b.append(favicon(v.url), body);
    b.title = v.url;
    b.onclick = () => openUrl(v.url);
    c.append(b);
  }
  return c;
}

function focus() {
  const now = Math.floor(Date.now() / 1000);
  const c = card("focus", "timer", "Focus", null);
  if (D.focus.until > now) {
    c.append(el("div", "big-line", `Until ${new Date(D.focus.until * 1000).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" })}`));
  } else {
    const row = el("div", "focus-presets");
    for (const m of [25, 50]) {
      const b = el("button", "btn", `${m} min`);
      b.onclick = () => { api("focus_start", { minutes: m, sites: D.focus.sites }); refresh(); };
      row.append(b);
    }
    c.append(row);
  }
  if (D.time) c.append(el("div", "muted", `${Math.round(D.time / 60)} min on the web today`));
  const wh = el("div", "sh sub-h");
  wh.append(ic("tree-structure", "sm"), el("span", "", "Work"), el("span", "grow"));
  const nw = el("button", "link-btn", "New");
  nw.onclick = () => api("open_work");
  wh.append(nw);
  c.append(wh);
  if (!D.works.length) c.append(el("div", "empty", "Describe an outcome and helpers work on it."));
  for (const w of D.works) {
    const b = el("button", "swork");
    b.append(el("span", "dot " + w.status), el("span", "", w.title));
    b.onclick = () => { api("open_work"); setTimeout(() => api("work_select", { work: w.id }), 200); };
    c.append(b);
  }
  return c;
}

const BUILD = { today, notes, recent, focus };

// The day's figures along the foot of the calm layout, each a real number
// with somewhere to go: protection, time on the web or focus, tasks due.
let S = null;
function foot() {
  const box = $("sky-foot");
  const items = [];
  const chip = (icon, label, value, run, extra) => {
    const b = el("button", "sky-chip");
    b.append(ic(icon, "sm"), el("span", "", label));
    if (value !== null && value !== undefined) b.append(el("b", "", value));
    if (extra) b.append(extra);
    b.onclick = run;
    items.push(b);
  };
  const sh = S && S.shields;
  if (sh && sh.enabled !== false) chip("shield-check", "Ads & trackers blocked", String(sh.blocked_total || 0), () => api("open_settings", { pane: "privacy" }));
  const now = Math.floor(Date.now() / 1000);
  const dur = (s) => { const m = Math.round(s / 60); return m >= 60 ? `${Math.floor(m / 60)}h ${m % 60}m` : `${m}m`; };
  if (D.focus.until > now) {
    const bar = el("i", "sky-bar");
    const left = D.focus.until - now;
    const inner = el("i");
    inner.style.width = Math.max(4, Math.min(100, 100 - (left / (25 * 60)) * 100)) + "%";
    bar.append(inner);
    chip("timer", "Focus", `${dur(left)} left`, () => api("open_hub", { pane: "focus" }), bar);
  } else {
    chip("timer", "On the web", dur(D.time || 0), () => api("open_hub", { pane: "focus" }));
  }
  const end = Math.floor(new Date(new Date().setHours(23, 59, 59)).getTime() / 1000);
  const due = D.tasks.filter((t) => t.due && t.due <= end && t.due >= now).length;
  const late = D.tasks.filter((t) => t.due && t.due < now).length;
  chip("list-checks", "Due today", String(due), () => api("open_tasks"), el("span", "sky-sub", late ? `${late} overdue` : "Nothing overdue"));
  box.replaceChildren(...items);
}

let skyKey = "";
function drawSky(force) {
  const scene = dsurfTheme.isDark() ? "night" : "day";
  const st = $("sky-stage");
  const key = `${scene}|${st.clientWidth}x${st.clientHeight}|${devicePixelRatio}|${document.body.classList.contains("calm")}`;
  if (!force && key === skyKey) return;
  skyKey = key;
  document.body.dataset.scene = scene;
  const m = $("sky-mark").getBoundingClientRect();
  // Hold the sky calmer behind the name and the time under it.
  const quiet = m.width ? { x: m.left + m.width / 2, y: m.top + m.height * 0.8, rx: Math.min(m.width, 620) * 0.8, ry: m.height * 1.9 } : null;
  dsurfSky.draw($("sky"), scene, quiet).catch((e) => console.error("sky:", e && e.message || e));
}
let skyResize = 0;
addEventListener("resize", () => { clearTimeout(skyResize); skyResize = setTimeout(() => { if (!$("sky-stage").hidden) drawSky(); }, 120); });

function render() {
  clock();
  if (!D) return;
  const l = layout();
  document.body.classList.toggle("calm", l.style === "sky");
  if (!$("sky-stage").hidden) drawSky();
  foot();
  $("tiles").hidden = !l.tiles || !D.top.length;
  $("tiles").replaceChildren(...D.top.map((s) => {
    const a = el("button", "tile");
    a.append(favicon(s.url), el("span", "tn", host(s.url)));
    a.title = s.title || s.url;
    a.onclick = () => openUrl(s.url);
    return a;
  }));
  const shown = l.order.filter((k) => !l.hidden.includes(k));
  // As many columns as list widgets, so a hidden one leaves no gap.
  $("widgets").style.setProperty("--wcols", String(Math.max(1, shown.filter((k) => k !== "focus").length)));
  $("widgets").replaceChildren(...shown.map((k) => BUILD[k]()));
}

$("close").onclick = () => api("dock_close");
document.addEventListener("keydown", (e) => { if (e.key === "Escape") api("dock_close"); });
window.dsurf = {
  update(state) {
    dsurfTheme.apply(state);
    S = state;
    if (!$("sky-stage").hidden) drawSky();
    if (D && document.body.classList.contains("calm")) foot();
  },
  start(d) { D = d; render(); },
};
applyBg();
setTimeout(() => $("q").focus(), 50);
api("start_ready");
