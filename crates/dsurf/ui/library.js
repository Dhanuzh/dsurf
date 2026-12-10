// dsurf Library: history (search, by day, clear ranges), downloads,
// boosts and recently closed tabs.
"use strict";

const W = new URLSearchParams(location.search).get("w");
const $ = (id) => document.getElementById(id);
let L = null; // library data
let tab = "history";
let q = "";

function api(cmd, args = {}) {
  const c = encodeURIComponent(JSON.stringify({ cmd, ...args }));
  fetch(`/api?w=${W}&c=${c}`).catch(() => {});
}
function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}
function btn(label, fn, cls = "btn", icon) {
  const b = el("button", cls);
  if (icon) b.append(dsurfIcons.ic(icon, "sm"));
  if (label) b.append(label);
  b.onclick = fn;
  return b;
}
const ic = (n, c) => dsurfIcons.ic(n, c);
function host(url) { try { return new URL(url).hostname.replace(/^www\./, ""); } catch { return url; } }
function fav(url) {
  const f = el("span", "fav");
  try {
    const u = new URL(url);
    if (u.protocol === "https:") {
      const img = el("img");
      img.src = u.origin + "/favicon.ico";
      img.alt = "";
      img.onerror = () => { img.remove(); f.textContent = host(url)[0]?.toUpperCase() || "•"; };
      f.append(img);
      return f;
    }
  } catch {}
  f.textContent = "•";
  return f;
}
function size(n) {
  if (!(n > 0)) return "";
  const u = ["B", "KB", "MB", "GB"];
  let i = 0;
  while (n >= 1024 && i < u.length - 1) { n /= 1024; i++; }
  return `${n.toFixed(i ? 1 : 0)} ${u[i]}`;
}

function emptyState(icon, title, text, action) {
  const e = el("div", "empty big-empty");
  const i = el("span", "e-ic");
  i.append(ic(icon));
  e.append(i, el("div", "e-t", title));
  if (text) e.append(el("div", "e-d", text));
  if (action) e.append(btn(action[0], action[1], "btn primary", action[2]));
  return e;
}

const TABS = [
  ["history", "clock-counter-clockwise", "History"],
  ["bookmarks", "bookmarks-simple", "Bookmarks"],
  ["downloads", "download-simple", "Downloads"],
  ["boosts", "magic-wand", "Boosts"],
  ["closed", "arrow-counter-clockwise", "Recently closed"],
];
function countLinks(nodes) { return (nodes || []).reduce((n, x) => n + (x.url ? 1 : countLinks(x.children)), 0); }

function counts() {
  return {
    history: L.history.length,
    bookmarks: countLinks(L.bookmarks),
    downloads: L.downloads.length,
    boosts: L.boosts.length,
    closed: L.closed.length,
  };
}

function renderTabs() {
  const n = counts();
  const footer = el("div", "lib-foot");
  if (L.profile) footer.append(ic("user-circle", "sm"), el("span", "", `Profile: ${L.profile}`));
  footer.append(btn("Import…", () => api("open_settings", { pane: "import" }), "btn ghost small", "tray-arrow-down"));
  $("tabs").replaceChildren(...TABS.map(([id, ic, name]) => {
    const b = el("button", "lib-tab");
    b.setAttribute("role", "tab");
    b.setAttribute("aria-selected", String(id === tab));
    const i = el("span", "tic");
    i.append(dsurfIcons.ic(ic, "sm"));
    b.append(i, el("span", "", name), el("span", "n", String(n[id])));
    b.onclick = () => {
      if (tab === id) return;
      tab = id;
      if (q) { q = ""; api("library_query", { text: "" }); }
      render(true);
    };
    return b;
  }), el("span", "grow"), footer);
}

function dayLabel(secs, now) {
  const d = new Date(secs * 1000), t = new Date(now * 1000);
  const start = new Date(t.getFullYear(), t.getMonth(), t.getDate()).getTime() / 1000;
  if (secs >= start) return "Today";
  if (secs >= start - 86400) return "Yesterday";
  if (secs >= start - 6 * 86400) return d.toLocaleDateString(undefined, { weekday: "long" });
  return d.toLocaleDateString(undefined, { year: "numeric", month: "long", day: "numeric" });
}

function historyView() {
  const head = el("div", "lib-head");
  head.append(el("h1", "", "History"));
  const search = el("input", "input");
  search.type = "search";
  search.placeholder = "Search history";
  search.value = q;
  search.style.width = "240px";
  let t = null;
  search.oninput = () => { clearTimeout(t); t = setTimeout(() => { q = search.value; api("library_query", { text: q }); }, 160); };
  const clear = btn("Clear…", (e) => clearMenu(e.currentTarget), "btn", "broom");
  head.append(search, clear);
  const out = [head];
  if (!L.history.length) out.push(q ? emptyState("magnifying-glass", "No pages match", `Nothing in your history matches “${q}”.`)
    : emptyState("clock-counter-clockwise", "No history yet", "Pages you visit in this profile show up here, grouped by day.", ["Import from another browser", () => api("open_settings", { pane: "import" }), "tray-arrow-down"]));
  let lastDay = null, list = null;
  const sorted = q ? L.history : [...L.history].sort((a, b) => b.last - a.last);
  for (const v of sorted) {
    const day = q ? "Matches" : dayLabel(v.last, L.now);
    if (day !== lastDay) { out.push(el("div", "day", day)); list = el("div", "list"); out.push(list); lastDay = day; }
    const r = el("div", "entry");
    r.title = v.url;
    const txt = el("div", "txt");
    txt.append(el("div", "t", v.title || host(v.url)), el("div", "u", v.url));
    const when = el("span", "when", new Date(v.last * 1000).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" }));
    const x = btn("", (e) => { e.stopPropagation(); api("history_delete", { url: v.url }); }, "icon-btn x", "x");
    x.title = "Forget this page";
    r.append(fav(v.url), txt, when, x);
    r.onclick = () => api("open_url", { url: v.url, new_tab: true });
    list.append(r);
  }
  setTimeout(() => { if (document.activeElement === document.body) search.focus(); }, 0);
  return out;
}

function clearMenu(anchor) {
  const old = document.querySelector(".menu-pop");
  if (old) { old.remove(); return; }
  const m = el("div", "menu-pop");
  for (const [h, t] of [[1, "Last hour"], [12, "Last 12 hours"], [24, "Today"], [168, "Last week"], [720, "Last month"], [0, "Everything"]]) {
    m.append(btn(t, () => { m.remove(); api("history_clear_range", { hours: h }); }, ""));
  }
  const r = anchor.getBoundingClientRect();
  m.style.top = r.bottom + 4 + "px";
  m.style.left = Math.min(r.left, innerWidth - 190) + "px";
  document.body.append(m);
}
document.addEventListener("mousedown", (e) => {
  const m = document.querySelector(".menu-pop");
  if (m && !m.contains(e.target) && !e.target.textContent.startsWith("Clear")) m.remove();
});

// Speed per in-progress download, from the last two updates.
const dlSpeed = new Map();
function dlRate(d) {
  const now = Date.now();
  const prev = dlSpeed.get(d.id);
  let rate = prev ? prev.rate : 0;
  if (prev && now - prev.t > 400) rate = Math.max(0, ((d.received - prev.r) * 1000) / (now - prev.t)) * 0.6 + prev.rate * 0.4;
  if (!prev || now - prev.t > 400) dlSpeed.set(d.id, { t: now, r: d.received, rate });
  return rate;
}
function eta(sec) {
  if (!isFinite(sec) || sec <= 0) return "";
  return sec < 60 ? `${Math.ceil(sec)} s left` : sec < 3600 ? `${Math.ceil(sec / 60)} min left` : `${(sec / 3600).toFixed(1)} h left`;
}
function dayTime(secs) {
  if (!secs) return "";
  const d = new Date(secs * 1000), now = new Date();
  return d.toDateString() === now.toDateString()
    ? d.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" })
    : d.toLocaleDateString(undefined, { month: "short", day: "numeric" });
}

function downloadsView() {
  const head = el("div", "lib-head");
  head.append(el("h1", "", "Downloads"), btn("Clear list", () => { api("downloads_clear"); setTimeout(() => api("library_query", { text: q }), 120); }));
  const out = [head];
  const ql = q.trim().toLowerCase();
  const items = L.downloads.filter((d) => !ql || (d.name || "").toLowerCase().includes(ql) || (d.url || "").toLowerCase().includes(ql));
  if (!items.length) { out.push(ql ? emptyState("magnifying-glass", "No downloads match", "") : emptyState("download-simple", "Nothing downloaded yet", "Files you download show up here with their progress. Open them or show them in their folder.")); return out; }
  const list = el("div", "list");
  for (const d of items) {
    const r = el("div", "entry dl " + d.state);
    const txt = el("div", "txt");
    let state;
    if (d.state === "in_progress") {
      const rate = dlRate(d);
      state = `${size(d.received)} of ${size(d.total) || "?"}` + (rate > 0 ? ` · ${size(rate)}/s` : "") + (rate > 0 && d.total > 0 ? ` · ${eta((d.total - d.received) / rate)}` : "");
    } else {
      state = d.state === "complete" ? size(d.total || d.received) : d.state === "canceled" ? "Canceled" : "Failed";
    }
    let host = "";
    try { host = new URL(d.url).hostname.replace(/^www\./, ""); } catch {}
    txt.append(el("div", "t", d.name || "download"), el("div", "u", [state, host, dayTime(d.at)].filter(Boolean).join(" · ")));
    if (d.state === "in_progress") {
      const bar = el("div", "bar-prog");
      const i = el("i");
      i.style.width = d.total > 0 ? Math.round((100 * d.received) / d.total) + "%" : "30%";
      bar.append(i);
      txt.append(bar);
    }
    const acts = el("div", "acts");
    if (d.state === "in_progress") acts.append(btn("Cancel", () => api("download_cancel", { id: d.id }), "btn", "x"));
    else {
      if (d.state === "complete") {
        acts.append(btn("Open", () => api("download_open", { id: d.id }), "btn"), btn("", () => api("download_show", { id: d.id }), "btn icon-only", "folder-open"));
      } else if (d.url && /^https?:/.test(d.url)) {
        acts.append(btn("Retry", () => { api("download_retry", { id: d.id }); setTimeout(() => api("library_query", { text: q }), 300); }, "btn", "arrow-clockwise"));
      }
      acts.append(btn("", () => { api("download_remove", { id: d.id }); setTimeout(() => api("library_query", { text: q }), 120); }, "btn icon-only ghost", "trash"));
    }
    acts.lastChild && (acts.lastChild.title = acts.lastChild.title || "Remove from list");
    const f = el("span", "fav");
    f.append(ic(d.state === "complete" ? "file" : d.state === "in_progress" ? "download-simple" : "warning", "sm"));
    r.append(f, txt, acts);
    if (d.state === "complete") r.ondblclick = () => api("download_open", { id: d.id });
    list.append(r);
  }
  out.push(list);
  return out;
}

function boostsView() {
  const out = [];
  const head = el("div", "lib-head");
  head.append(el("h1", "", "Boosts"));
  out.push(head, el("p", "muted", "Boosts restyle a website just for you: colours, dark mode, fonts, text size and your own CSS. Open a site and press Ctrl+Alt+B."));
  if (!L.boosts.length) { out.push(emptyState("magic-wand", "No boosts yet", "A boost restyles a site the way you like: colours, fonts, hidden clutter. Open a site and press Ctrl+Alt+B.")); return out; }
  const g = el("div", "boost-cards");
  for (const b of L.boosts) {
    const c = el("div", "bcard");
    const sw = el("div", "sw");
    sw.style.background = b.color ? `linear-gradient(135deg, hsl(${b.hue} 80% 55%), hsl(${(b.hue + 40) % 360} 80% 45%))` : b.invert ? "linear-gradient(135deg,#111,#444)" : "var(--hover)";
    const row = el("div", "opt");
    row.append(
      btn("Open", () => api("open_url", { url: "https://" + b.host + "/", new_tab: true })),
      el("span", "grow"),
      btn("Delete", () => api("boost_delete", { host: b.host }), "btn danger"),
    );
    c.append(sw, el("div", "h", b.host), el("div", "muted", [b.color && "colour", b.invert && "dark mode", b.font && "font", !b.enabled && "off"].filter(Boolean).join(" · ") || "custom"), row);
    g.append(c);
  }
  out.push(g);
  return out;
}

function closedView() {
  const head = el("div", "lib-head");
  head.append(el("h1", "", "Recently closed"), btn("Reopen last", () => api("closed_reopen"), "btn primary", "arrow-counter-clockwise"));
  const out = [head];
  if (!L.closed.length) { out.push(emptyState("arrow-counter-clockwise", "No closed tabs", "Tabs you close in this session can be reopened from here, or with Ctrl+Shift+T.")); return out; }
  const list = el("div", "list");
  for (const c of L.closed) {
    const r = el("div", "entry");
    const txt = el("div", "txt");
    txt.append(el("div", "t", c.title || host(c.url)), el("div", "u", c.url));
    r.append(fav(c.url), txt);
    r.onclick = () => api("open_url", { url: c.url, new_tab: true });
    list.append(r);
  }
  out.push(list);
  return out;
}

// ---------------------------------------------------------------- bookmarks
const openFolders = new Set();
function bookmarksView() {
  const head = el("div", "lib-head");
  head.append(el("h1", "", "Bookmarks"));
  const search = el("input", "input");
  search.type = "search";
  search.placeholder = "Search bookmarks";
  search.value = q;
  search.style.width = "240px";
  search.oninput = () => { q = search.value; render(); };
  head.append(search);
  const out = [head];
  const roots = L.bookmarks || [];
  if (!roots.length) {
    out.push(emptyState("star", "No bookmarks yet", "Press Ctrl+D or the star in the address bar, or bring them over from another browser.",
      ["Import from another browser", () => api("open_settings", { pane: "import" }), "tray-arrow-down"]));
    return out;
  }
  const filtered = (nodes) => {
    if (!q) return nodes;
    const ql = q.toLowerCase();
    const walk = (ns) => ns.flatMap((n) => n.url
      ? ((n.title || "").toLowerCase().includes(ql) || n.url.toLowerCase().includes(ql) ? [n] : [])
      : walk(n.children || []));
    return walk(nodes);
  };
  const list = el("div", "list");
  const draw = (nodes, depth) => {
    for (const n of nodes) {
      if (n.url) {
        const r = el("div", "entry");
        r.style.paddingLeft = 12 + depth * 18 + "px";
        r.title = n.url;
        const txt = el("div", "txt");
        txt.append(el("div", "t", n.title || host(n.url)), el("div", "u", n.url));
        const x = btn("", (e) => { e.stopPropagation(); api("bookmark_remove", { id: n.id }); }, "icon-btn x", "trash");
        x.title = "Delete bookmark";
        r.append(fav(n.url), txt, x);
        r.onclick = () => api("open_url", { url: n.url, new_tab: true });
        list.append(r);
      } else {
        const open = openFolders.has(n.id);
        const r = el("div", "entry folder-row" + (open ? " open" : ""));
        r.style.paddingLeft = 12 + depth * 18 + "px";
        const chev = el("span", "chev");
        chev.append(ic("caret-right", "xs"));
        const f = el("span", "fav fold");
        f.append(ic(open ? "folder-open" : "folder-simple", "sm"));
        const x = btn("", (e) => { e.stopPropagation(); api("bookmark_remove", { id: n.id }); }, "icon-btn x", "trash");
        x.title = "Delete folder and its bookmarks";
        r.append(chev, f, el("div", "txt t", n.title), el("span", "when", String(countLinks(n.children))), x);
        r.onclick = () => { open ? openFolders.delete(n.id) : openFolders.add(n.id); render(); };
        list.append(r);
        if (open) draw(n.children || [], depth + 1);
      }
    }
  };
  const nodes = filtered(roots);
  if (q && !nodes.length) out.push(el("div", "empty", "No bookmarks match."));
  draw(nodes, 0);
  if (list.childElementCount) out.push(list);
  return out;
}

function render(switched) {
  if (!L) return;
  renderTabs();
  const v = { history: historyView, bookmarks: bookmarksView, downloads: downloadsView, boosts: boostsView, closed: closedView }[tab]();
  if (switched) { const i = $("inner"); i.classList.remove("anim-rise"); void i.offsetWidth; i.classList.add("anim-rise"); }
  const a = document.activeElement;
  const typing = a && a.type === "search";
  const pos = typing ? a.selectionStart : 0;
  $("inner").replaceChildren(...v);
  if (typing) {
    const s = $("inner").querySelector('input[type="search"]');
    if (s) { s.focus(); s.setSelectionRange(pos, pos); }
  }
}

let toastTimer = null;
window.dsurf = {
  update(state) { dsurfTheme.apply(state); },
  library(data) { L = data; render(); },
  // Live download progress while the page is open.
  downloads(list) { if (!L) return; L.downloads = list; if (tab === "downloads") render(); },
  // Ctrl+J: open at a section (history, bookmarks, downloads…).
  section(id) { if (tab === id) return; tab = id; if (L) render(true); },
  toast(t) {
    $("toast").replaceChildren(dsurfIcons.ic("check-circle", "sm"), el("span", "", t));
    $("toast").hidden = false;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => { $("toast").hidden = true; }, 2200);
  },
};
$("close").onclick = () => dsurfClosePage(api);
document.addEventListener("keydown", (e) => { if (e.key === "Escape") dsurfClosePage(api, true); });
api("library_ready");
