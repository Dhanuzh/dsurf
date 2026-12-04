// dsurf sidebar. Talks to the browser process through
// fetch("/api?c=<json>"); the browser pushes state with dsurf.update().
//
// Rendering is keyed: rows are reused while their data is unchanged, so a
// state push touches only what changed (no favicon reloads, hover kept),
// and new / closed tabs animate in and out.
"use strict";

const W = new URLSearchParams(location.search).get("w");
const $ = (id) => document.getElementById(id);
let S = null; // last state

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
const icon = (name, cls) => dsurfIcons.ic(name, cls);
const glyph = (v, cls) => dsurfIcons.glyph(v, cls);
function iconBtn(name, cls, title, fn) {
  const b = el("button", cls);
  b.append(icon(name, "sm"));
  if (title) { b.title = title; b.setAttribute("aria-label", title); }
  if (fn) b.onclick = (e) => { e.stopPropagation(); fn(e); };
  return b;
}
function setIcon(btn, name, cls) {
  if (btn.dataset.icon === name) return;
  btn.dataset.icon = name;
  // A placeholder <i data-ic> not yet turned into an svg counts too, or
  // a window that renders early ends up with two icons in one button.
  const old = btn.querySelector("svg.ic, i[data-ic]");
  const n = icon(name, cls);
  if (old) old.replaceWith(n); else btn.prepend(n);
}

function faviconUrl(tab) {
  if (tab.favicon && /^https:/.test(tab.favicon)) return tab.favicon;
  // Page did not report one (yet): try the site's default icon.
  try {
    const u = new URL(tab.url);
    if (u.protocol === "https:") return `${u.origin}/favicon.ico`;
  } catch {}
  return "";
}

const brokenIcons = new Set();

function favicon(tab) {
  const f = el("span", "fav");
  const src = faviconUrl(tab);
  if (src && !brokenIcons.has(src)) {
    f.classList.add("img");
    const img = el("img");
    img.decoding = "async";
    img.src = src;
    img.alt = "";
    img.onerror = () => { brokenIcons.add(src); img.remove(); f.classList.remove("img"); f.textContent = letter(tab); };
    f.append(img);
  } else if (!tab.url || tab.url === "about:blank") {
    f.classList.add("img");
    f.append(icon("globe-simple", "sm"));
  } else {
    f.textContent = letter(tab);
  }
  return f;
}

function letter(tab) {
  try { return new URL(tab.url).hostname.replace(/^www\./, "")[0].toUpperCase(); }
  catch { return "•"; }
}

function label(tab) {
  return tab.title || tab.url || "New tab";
}

// ---------------------------------------------------------------- keyed lists

// Rows cached by key; a row is rebuilt only when its signature changes.
const rowCache = new Map(); // key -> { sig, node }
let animateEnter = false; // false during the first render and space switches

/// Make `box`'s children the nodes of `specs` ([{key, sig, make, leave}])
/// in order, reusing cached nodes; removed rows with `leave` animate out.
function sync(box, specs) {
  // FLIP: remember where rows were, so moved rows glide to their new place.
  const before = new Map();
  if (animateEnter) for (const c of box.children) if (c._key !== undefined && !c.classList.contains("leave")) before.set(c, c.getBoundingClientRect().top);
  const want = new Set();
  const nodes = specs.map((s) => {
    want.add(s.key);
    const c = rowCache.get(s.key);
    if (c && c.sig === s.sig) { if (s.update) s.update(c.node); return c.node; }
    const node = s.make();
    node._key = s.key;
    if (s.update) s.update(node);
    node._leave = s.leave;
    if (c && c.node.parentNode === box) {
      c.node.replaceWith(node);
    } else if (!c && animateEnter && s.leave) {
      node.classList.add("enter");
      node.addEventListener("animationend", () => node.classList.remove("enter"), { once: true });
    }
    rowCache.set(s.key, { sig: s.sig, node });
    return node;
  });
  for (const child of [...box.children]) {
    if (child.classList.contains("leave")) continue;
    if (child._key === undefined || !want.has(child._key)) {
      if (child._key !== undefined && rowCache.get(child._key)?.node === child) rowCache.delete(child._key);
      if (child._leave && animateEnter) {
        child.classList.add("leave");
        child.addEventListener("animationend", () => child.remove(), { once: true });
        setTimeout(() => child.remove(), 400);
      } else {
        child.remove();
      }
    }
  }
  let cursor = box.firstChild;
  for (const n of nodes) {
    while (cursor && cursor.classList && cursor.classList.contains("leave")) cursor = cursor.nextSibling;
    if (n === cursor) { cursor = cursor.nextSibling; continue; }
    box.insertBefore(n, cursor);
  }
  if (!before.size || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
  for (const [n, top] of before) {
    if (!n.isConnected) continue;
    const dy = top - n.getBoundingClientRect().top;
    if (Math.abs(dy) < 1) continue;
    n.animate([{ transform: `translateY(${dy}px)` }, { transform: "none" }], { duration: 260, easing: "cubic-bezier(.2,.8,.2,1)" });
  }
}

function tabSig(tab, section) {
  // `loading` is left out: it flips often and is toggled in place (no
  // rebuild, so the favicon does not reload or flicker).
  return [section, tab.title, tab.url, tab.favicon, tab.id === S.active, S.split.includes(tab.id),
    tab.lifecycle, tab.playing, tab.muted, tab.renamed, tab.blocked, tab.pinned_url].join("\u0001");
}

// ---------------------------------------------------------------- rendering

function tabRow(tab, section) {
  const b = el("div", "tab");
  b.setAttribute("role", "button");
  b.tabIndex = 0;
  b.dataset.id = tab.id;
  b.dataset.section = section;
  b.title = `${label(tab)}\n${tab.url}` + (tab.blocked ? `\n${tab.blocked} requests blocked` : "") +
    (tab.lifecycle !== "active" ? `\n(${tab.lifecycle === "discarded" ? "asleep" : tab.lifecycle})` : "");
  if (tab.id === S.active) b.classList.add("active");
  if (S.split.includes(tab.id)) b.classList.add("split");
  if (tab.lifecycle === "discarded") b.classList.add("asleep");
  if (tab.lifecycle === "frozen") b.classList.add("frozen");
  b.append(favicon(tab), el("span", "title" + (tab.renamed ? " renamed" : ""), label(tab)));
  if (tab.playing || tab.muted) {
    b.append(iconBtn(tab.muted ? "speaker-slash" : "speaker-high", "audio", tab.muted ? "Unmute" : "Mute",
      () => api("media_mute", { tab: tab.id })));
  }
  b.ondblclick = (e) => { e.preventDefault(); renameTab(tab); };
  b.append(iconBtn(section === "pinned" ? "minus" : "x", "close", section === "pinned" ? "Close (stays pinned)" : "Close tab",
    () => api("close_tab", { tab: tab.id })));
  b.onclick = (e) => {
    if ((e.ctrlKey || e.metaKey) && S.active && S.active !== tab.id) {
      api("split", { tabs: [S.active, tab.id] });
    } else {
      api("activate", { tab: tab.id });
    }
  };
  b.onauxclick = (e) => { if (e.button === 1) api("close_tab", { tab: tab.id }); };
  b.oncontextmenu = (e) => { e.preventDefault(); tabMenu(tab, section, e.clientX, e.clientY); };
  b.onkeydown = (e) => { if (e.key === "Enter") b.click(); };
  // Drag to reorder within a section, or onto a workspace button.
  b.draggable = true;
  b.ondragstart = (e) => {
    e.dataTransfer.setData("text/dsurf-tab", String(tab.id));
    // Dropped on the page, this splits the view (the engine reads it).
    e.dataTransfer.setData("text/plain", `dsurf-tab:${tab.id}`);
    e.dataTransfer.effectAllowed = "copyMove";
    b.classList.add("dragging");
  };
  b.ondragend = () => b.classList.remove("dragging");
  b.ondragover = (e) => { e.preventDefault(); b.classList.add("drop-before"); };
  b.ondragleave = () => b.classList.remove("drop-before");
  b.ondrop = (e) => {
    e.preventDefault();
    b.classList.remove("drop-before");
    const id = Number(e.dataTransfer.getData("text/dsurf-tab"));
    if (!id || id === tab.id) return;
    const list = [...b.parentElement.children].filter((n) => n.dataset.id).map((n) => Number(n.dataset.id));
    let index = list.indexOf(tab.id);
    const from = list.indexOf(id);
    if (from !== -1 && from < index) index -= 1;
    api("move_tab", { tab: id, index });
  };
  return b;
}

let leaveTimer = null;
document.addEventListener("mouseenter", () => {
  clearTimeout(leaveTimer);
  if (S && S.compact && !S.peeking) api("peek");
});
document.documentElement.addEventListener("mouseleave", () => {
  if (!S || !S.compact || !S.peeking) return;
  clearTimeout(leaveTimer);
  leaveTimer = setTimeout(() => {
    const busy = document.activeElement && ["INPUT", "TEXTAREA"].includes(document.activeElement.tagName)
      || !$("menu").hidden;
    if (!busy) api("end_peek");
  }, 350);
});
document.addEventListener("mousemove", () => {
  // mouseenter on document is unreliable in some embedders.
  if (S && S.compact && !S.peeking && document.body.classList.contains("edge")) api("peek");
}, { passive: true });

function text(node, t) { if (node.textContent !== t) node.textContent = t; }

// Compact sidebar: closing keeps the content until the glide has covered
// it; opening uncovers it with a short fade.
let edgeTimer = 0;
let edgeNow = null;
function setEdge(on) {
  if (on === edgeNow) return;
  const first = edgeNow === null;
  edgeNow = on;
  clearTimeout(edgeTimer);
  const b = document.body;
  if (on) {
    if (first) b.classList.add("edge");
    else edgeTimer = setTimeout(() => b.classList.add("edge"), 200);
  } else if (b.classList.contains("edge")) {
    b.classList.remove("edge");
    b.classList.add("opening");
    edgeTimer = setTimeout(() => b.classList.remove("opening"), 300);
  }
}

// Page loading line: grows while loading, sweeps to the end when done.
// Redirect hops (off and on again within a moment) do not restart it.
let loadOffTimer = 0;
let loadOn = false;
function setLoading(on) {
  const bar = $("load-bar");
  if (on) {
    clearTimeout(loadOffTimer);
    loadOffTimer = 0;
    if (loadOn) return;
    loadOn = true;
    bar.classList.remove("done");
    const i = bar.firstElementChild;
    if (i) { i.style.transform = ""; void i.offsetWidth; }
    bar.classList.add("on");
    return;
  }
  if (!loadOn || loadOffTimer) return;
  loadOffTimer = setTimeout(() => {
    loadOffTimer = 0;
    loadOn = false;
    const i = bar.firstElementChild;
    if (i) {
      // Freeze the line where it is, then sweep it to the end.
      i.style.transform = getComputedStyle(i).transform;
      bar.classList.remove("on");
      void i.offsetWidth;
      bar.classList.add("done");
      i.style.transform = "";
    } else bar.classList.remove("on");
  }, 160);
}

let lastSpace = null;
let lastSpaceIndex = 0;
let lastBlocked = 0;
let rendered = false;

function render() {
  if (!S) return;
  setEdge(S.compact && !S.peeking);
  document.body.classList.toggle("right", !!S.sidebar_right);
  document.body.classList.toggle("private", !!S.private);
  // The bookmarks bar carries the window buttons when it is on.
  // Full-page panels (settings, library, work…) hide the bar: keep the
  // sidebar's buttons then.
  const fullPage = ["settings.html", "library.html", "work.html", "welcome.html", "start.html"].includes(S.dock);
  document.body.classList.toggle("topbar", (!S.prefs || S.prefs.bookmarks_bar !== false) && !fullPage);
  const ws = S.workspaces.find((w) => w.id === S.current) || S.workspaces[0];
  const P = S.prefs || {};
  dsurfTheme.apply(S);
  if (S.private) document.documentElement.dataset.theme = "dark";
  // The window around the page card takes the space colour too.
  if (dsurfTheme.solidBg && dsurfTheme.solidBg !== lastWindowBg) {
    lastWindowBg = dsurfTheme.solidBg;
    api("window_bg", { color: lastWindowBg });
  }
  compactFlash(P);
  // Space switch: slide the lists in from the side we moved towards.
  const spaceIndex = S.workspaces.indexOf(ws);
  const switched = rendered && lastSpace !== ws.id;
  animateEnter = rendered && !switched;
  if (switched) {
    const lists = $("lists");
    lists.classList.remove("slide-l", "slide-r");
    void lists.offsetWidth;
    lists.classList.add(spaceIndex > lastSpaceIndex ? "slide-r" : "slide-l");
    setTimeout(() => lists.classList.remove("slide-l", "slide-r"), 320);
  }
  lastSpace = ws.id;
  lastSpaceIndex = spaceIndex;

  const nav = S.nav;
  $("back").disabled = !(nav && nav.can_back);
  $("forward").disabled = !(nav && nav.can_forward);
  const loading = !!(nav && nav.loading);
  setIcon($("reload"), loading ? "x" : "arrow-clockwise");
  $("reload").title = loading ? "Stop" : "Reload (Ctrl+R)";
  setLoading(loading);
  text($("domain"), nav && nav.url && nav.url !== "about:blank"
    ? (P.domain_only === false ? nav.url.replace(/^https?:\/\//, "") : domainOf(nav.url))
    : "Search or enter address");
  const secure = !!(nav && /^https:/.test(nav.url || ""));
  setIcon($("lock"), secure ? "lock-simple" : "magnifying-glass", "sm");
  $("lock").classList.toggle("secure", secure);
  $("address").title = S.route ? `Search or enter address (Ctrl+L) · this site opens in ${S.route}` : "Search or enter address (Ctrl+L)";
  const web = !!(nav && /^https?:/.test(nav.url || ""));
  $("bookmark").hidden = !web;
  $("share-btn").hidden = !web;
  setIcon($("bookmark"), nav && nav.bookmarked ? "star-fill" : "star", "sm");
  $("bookmark").classList.toggle("on", !!(nav && nav.bookmarked));
  $("bookmark").title = nav && nav.bookmarked ? "Remove bookmark (Ctrl+Shift+D)" : "Bookmark this page (Ctrl+Shift+D)";
  $("split").classList.toggle("on", S.split.length > 0);
  $("compact").classList.toggle("on", !!S.compact);

  const sh = S.shields;
  $("shields").hidden = !sh.enabled;
  $("shields-panel").classList.toggle("no-shields", !sh.enabled);
  $("sa-bookmark").classList.toggle("on", !!(nav && nav.bookmarked));
  setIcon($("sa-bookmark"), nav && nav.bookmarked ? "star-fill" : "star");
  const sec = $("site-sec");
  const secKey = secure ? "s" : web ? "i" : "n";
  if (sec.dataset.k !== secKey) {
    sec.dataset.k = secKey;
    sec.className = "chip " + (secure ? "secure" : web ? "insecure" : "");
    sec.replaceChildren(icon(secure ? "lock-simple" : "lock-simple-open", "xs"), document.createTextNode(secure ? "Secure connection" : web ? "Not secure" : "Browser page"));
  }
  if (sh.enabled) {
    const off = sh.mode === "off";
    $("shields").classList.toggle("off", off);
    setIcon($("shields"), off ? "shield-slash" : "shield-check");
    const n = nav ? nav.blocked : 0;
    text($("shields-count"), n ? (n > 99 ? "99+" : String(n)) : "");
    if (n > lastBlocked) { const c = $("shields-count"); c.classList.remove("bump"); void c.offsetWidth; c.classList.add("bump"); }
    lastBlocked = n;
    text($("shields-num"), String(n));
    text($("shields-host"), sh.host || "This page");
    for (const b of $("shields-modes").children) {
      b.setAttribute("aria-pressed", String(b.dataset.mode === sh.mode));
      b.setAttribute("aria-checked", String(b.dataset.mode === sh.mode));
      b.disabled = !sh.host;
    }
    text($("shields-stats"), off ? "Shields are off for this site" : `${sh.blocked_total} since start` + (sh.zapped ? ` · ${sh.zapped} zapped` : ""));
    $("zap-clear").disabled = !sh.zapped;
  }

  sync($("essentials"), S.essentials.map((t) => ({
    key: "e" + t.id,
    sig: [t.title, t.url, t.favicon, t.id === S.active, t.lifecycle].join("\u0001"),
    update: (n) => n.classList.toggle("loading", !!t.loading),
    make: () => {
      const b = el("button", "ess" + (t.id === S.active ? " active" : "") + (t.lifecycle === "discarded" ? " asleep" : ""));
      b.title = label(t);
      b.append(favicon(t));
      b.onclick = () => api("activate", { tab: t.id });
      b.oncontextmenu = (e) => { e.preventDefault(); tabMenu(t, "essential", e.clientX, e.clientY); };
      return b;
    },
  })));
  const wsKey = ws.icon + "|" + ws.name + "|" + ws.profile;
  if ($("ws-title").dataset.k !== wsKey) {
    $("ws-title").dataset.k = wsKey;
    $("ws-icon").replaceChildren(glyph(ws.icon));
    $("ws-name").textContent = ws.name;
    const prof = profileOf(ws);
    $("ws-profile").replaceChildren(...(prof ? [glyph(prof.icon), document.createTextNode(prof.name)] : []));
    $("ws-profile").title = prof ? `This space uses the “${prof.name}” profile (its own logins, cookies and history)` : "";
  }

  const loadingOf = (t) => (n) => n.classList.toggle("loading", !!t.loading);
  const pinned = ws.pinned.map((t) => ({ key: "t" + t.id, sig: tabSig(t, "pinned"), make: () => tabRow(t, "pinned"), leave: true, update: loadingOf(t) }));
  for (const f of ws.folders || []) {
    const count = f.feed ? (f.items || []).length : f.tabs.length;
    pinned.push({
      key: "f" + f.id,
      sig: [f.name, f.collapsed, count, f.feed].join("|"),
      make: () => folderHead(f, count),
    });
    pinned.push({
      key: "fb" + f.id,
      sig: [f.collapsed, f.tabs.map((t) => tabSig(t, "folder")).join("\u0002"), JSON.stringify(f.items || []), S.active].join("|"),
      make: () => folderBox(f),
      update: (n) => { for (const t of f.tabs) { const r = n.querySelector(`.tab[data-id="${t.id}"]`); if (r) r.classList.toggle("loading", !!t.loading); } },
    });
  }
  sync($("pinned"), pinned);

  sync($("media"), (S.media || []).slice(0, 2).map((t) => ({
    key: "m" + t.id,
    sig: [t.title, t.url, t.favicon, t.muted, t.playing].join("|"),
    make: () => mediaCard(t),
  })));
  sync($("downloads"), (S.downloads || []).map((d) => ({
    key: "d" + d.id,
    sig: [d.state, d.received, d.total, d.name].join("|"),
    make: () => downloadRow(d),
  })));
  const unread = S.inbox_unread || 0;
  $("agent-badge").hidden = !unread;
  text($("agent-badge"), String(unread));
  // A background task or Work helper waits for an OK: ask right here.
  const waiting = (S.tasks || []).filter((t) => t.approval);
  const ap = $("approve");
  if (waiting.length) {
    const t = waiting[0];
    const key = t.id + "|" + t.approval;
    if (ap.dataset.k !== key) {
      ap.dataset.k = key;
      text($("approve-task"), t.goal);
      text($("approve-why"), t.approval);
      text($("approve-n"), waiting.length > 1 ? `1 of ${waiting.length}` : "");
      $("approve-yes").onclick = () => { ap.hidden = true; ap.dataset.k = ""; api("task_approve", { task: t.id, allow: true }); };
      $("approve-no").onclick = () => { ap.hidden = true; ap.dataset.k = ""; api("task_approve", { task: t.id, allow: false }); };
      $("approve-watch").onclick = () => api("task_open", { task: t.id });
      ap.hidden = false;
      if (S.compact && !S.peeking) api("peek");
    }
  } else if (!ap.hidden) {
    ap.hidden = true;
    ap.dataset.k = "";
  }
  $("welcome").hidden = !S.welcome;
  $("glance-card").hidden = !S.glance;
  if (S.glance) text($("glance-title"), S.glance.title || domainOf(S.glance.url));
  const rows = ws.tabs.map((t) => ({ key: "t" + t.id, sig: tabSig(t, "tabs"), make: () => tabRow(t, "tabs"), leave: true, update: loadingOf(t) }));
  const ntb = P.new_tab_button || "list";
  $("new-tab").hidden = ntb !== "top";
  if (ntb === "list") {
    rows.push({
      key: "new", sig: "new", make: () => {
        const b = el("button", "row new-tab-row");
        b.append(icon("plus", "sm"), el("span", "", "New tab"));
        b.onclick = () => api("new_tab");
        return b;
      },
    });
  }
  sync($("tabs"), rows);
  animateDownloads(S.downloads || [], P);

  sync($("workspaces"), S.workspaces.map((w) => {
    const wp = profileOf(w);
    return {
      key: "w" + w.id,
      sig: [w.icon, w.name, w.id === S.current, wp && wp.id, wp && wp.color].join("|"),
      make: () => spaceButton(w, wp),
    };
  }));
  rendered = true;
}

function folderHead(f, count) {
  const head = el("div", "folder" + (f.collapsed ? "" : " open"));
  head.setAttribute("role", "button");
  const chev = el("span", "chev");
  chev.append(icon("caret-right", "xs"));
  const fic = el("span", "fic");
  fic.append(icon(f.feed ? "rss" : f.collapsed ? "folder-simple" : "folder-open", "sm"));
  head.append(chev, fic, el("span", "", f.name), el("span", "grow"), el("span", "muted", String(count)));
  if (f.feed) head.title = f.feed;
  head.onclick = () => {
    // Animate locally first; the browser's state push confirms it.
    head.classList.toggle("open");
    const box = head.nextElementSibling;
    if (box && box.classList.contains("folder-box")) box.classList.toggle("closed");
    api("toggle_folder", { folder: f.id });
  };
  head.oncontextmenu = (e) => { e.preventDefault(); folderMenu(f, e.clientX, e.clientY); };
  head.ondragover = (e) => e.preventDefault();
  head.ondrop = (e) => {
    e.preventDefault();
    const id = Number(e.dataTransfer.getData("text/dsurf-tab"));
    if (id) api("move_to_folder", { tab: id, folder: f.id });
  };
  return head;
}

function folderBox(f) {
  const outer = el("div", "folder-box" + (f.collapsed ? " closed" : ""));
  const box = el("div", "folder-tabs");
  if (!f.collapsed) {
    box.append(...f.tabs.map((t) => { const r = tabRow(t, "folder"); r.classList.toggle("loading", !!t.loading); return r; }));
    for (const it of f.items || []) {
      const row = el("div", "tab feed-item");
      row.setAttribute("role", "button");
      row.title = it.url;
      const fav = el("span", "fav");
      fav.append(icon("rss", "xs"));
      row.append(fav, el("span", "title", it.title));
      row.onclick = () => api("navigate", { text: it.url, new_tab: true });
      box.append(row);
    }
    if (f.feed && !(f.items || []).length) box.append(el("div", "muted", "Loading feed…"));
  }
  outer.append(box);
  return outer;
}

function mediaCard(t) {
  const c = el("div", "media-card" + (t.playing ? "" : " paused"));
  const eq = el("span", "eq");
  eq.append(el("i"), el("i"), el("i"));
  c.append(favicon(t), el("span", "t", label(t)), eq,
    iconBtn(t.playing ? "pause" : "play", "mini", "Play / pause", () => api("media_toggle", { tab: t.id })),
    iconBtn(t.muted ? "speaker-slash" : "speaker-high", "mini", t.muted ? "Unmute" : "Mute", () => api("media_mute", { tab: t.id })),
    iconBtn("arrow-square-out", "mini", "Go to tab", () => api("media_focus", { tab: t.id })));
  c.onclick = () => api("media_focus", { tab: t.id });
  return c;
}

function downloadRow(d) {
  const failed = d.state === "canceled" || d.state === "interrupted";
  const row = el("div", "dl" + (failed ? " failed" : d.state === "complete" ? " done" : ""));
  const dic = el("span", "dic");
  dic.append(icon(d.state === "complete" ? "check-circle" : failed ? "x-circle" : "download-simple", "sm"));
  const box = el("div", "grow");
  const info = el("div", "n", d.name || "download");
  info.title = d.path;
  box.append(info);
  if (d.state === "in_progress") {
    const bar = el("div", "bar");
    const fill = el("i");
    fill.style.width = d.total > 0 ? `${Math.round((100 * d.received) / d.total)}%` : "30%";
    bar.append(fill);
    box.append(bar);
  }
  const inProg = d.state === "in_progress";
  row.append(dic, box, iconBtn(inProg ? "x" : "folder-open", "mini", inProg ? "Cancel" : "Show in folder",
    () => api(inProg ? "download_cancel" : "download_show", { id: d.id })));
  return row;
}

function spaceButton(w, wp) {
  const b = el("button", "ws" + (w.id === S.current ? " current" : ""));
  b.append(glyph(w.icon));
  b.title = w.name + (wp ? ` · profile ${wp.name}` : "");
  if (wp) { const d = el("span", "pdot"); d.style.background = wp.color; b.append(d); }
  b.onclick = () => api("switch_workspace", { workspace: w.id });
  b.oncontextmenu = (e) => { e.preventDefault(); wsMenu(w, e.clientX, e.clientY); };
  b.ondragover = (e) => { e.preventDefault(); b.classList.add("drop"); };
  b.ondragleave = () => b.classList.remove("drop");
  b.ondrop = (e) => {
    e.preventDefault();
    b.classList.remove("drop");
    const id = Number(e.dataTransfer.getData("text/dsurf-tab"));
    if (id) api("move_to_workspace", { tab: id, workspace: w.id });
  };
  return b;
}

let lastWindowBg = null;

function profileOf(ws) {
  return ws && ws.profile ? (S.profiles || []).find((p) => p.id === ws.profile) || null : null;
}

// Compact mode: flash the sidebar briefly when the active tab changes.
let flashTab = null;
let flashTimer = null;
function compactFlash(P) {
  const changed = flashTab !== null && S.active !== flashTab;
  flashTab = S.active;
  if (!changed || !S.compact || S.peeking || P.compact_flash === false) return;
  api("peek");
  clearTimeout(flashTimer);
  flashTimer = setTimeout(() => {
    if (!document.querySelector("#side:hover")) api("end_peek");
  }, 1300);
}

// Zen-style download animation: a dot arcs from the page edge into the
// downloads list when a download starts.
const seenDownloads = new Set();
let downloadsPrimed = false;
function animateDownloads(list, P) {
  const fresh = list.filter((d) => !seenDownloads.has(d.id));
  for (const d of list) seenDownloads.add(d.id);
  if (!downloadsPrimed) { downloadsPrimed = true; return; }
  if (!fresh.length || P.download_animation === false) return;
  const target = $("downloads").getBoundingClientRect();
  const sx = S.sidebar_right ? 0 : innerWidth, sy = innerHeight * 0.3;
  const tx = target.left + 24, ty = target.top + 12;
  const dot = el("div", "dl-fly");
  document.body.append(dot);
  const start = performance.now(), dur = 700;
  const step = (now) => {
    const t = Math.min(1, (now - start) / dur);
    const e = 1 - Math.pow(1 - t, 3);
    const x = sx + (tx - sx) * e;
    const y = sy + (ty - sy) * e - Math.sin(Math.PI * e) * 120;
    dot.style.transform = `translate(${x}px, ${y}px) scale(${1 - 0.4 * e})`;
    if (t < 1) requestAnimationFrame(step);
    else { dot.remove(); $("downloads").classList.remove("pulse"); void $("downloads").offsetWidth; $("downloads").classList.add("pulse"); }
  };
  dot.style.left = "0px";
  dot.style.top = "0px";
  requestAnimationFrame(step);
}

function domainOf(url) {
  try { const u = new URL(url); return u.protocol.startsWith("http") ? u.hostname.replace(/^www\./, "") : url; }
  catch { return url; }
}

// ---------------------------------------------------------------- menus
// Items: [label, fn, icon?, opts?] · "-" separator · {head: "Title"} ·
// {zoom: true} (zoom row). opts: {check, danger, glyph, tab, kbd,
// sub: [items] (opens beside the item), disabled}.

function menuItems(box, items, nested) {
  box.replaceChildren(...items.map((it) => {
    if (it === "-") return el("div", "msep");
    if (it && it.head) return el("div", "mhead", it.head);
    if (it && it.zoom) return zoomRow();
    const [txt, fn, ic, o = {}] = it;
    const b = el("button", "mi" + (o.danger ? " danger" : ""));
    b.setAttribute("role", "menuitem");
    if (o.disabled) b.disabled = true;
    if (o.tab) b.append(favicon(o.tab));
    else if (o.glyph) b.append(glyph(o.glyph, "sm"));
    else b.append(ic ? icon(ic, "sm") : el("span", "glyph"));
    b.append(el("span", "lbl", txt));
    if (o.check) b.append(icon("check", "sm chk"));
    if (o.kbd) b.append(el("span", "kbd", o.kbd));
    if (o.sub) {
      const c = el("span", "sub-caret");
      c.append(icon("caret-right", "xs"));
      b.append(c);
      const open = () => openSub(b, o.sub);
      b.onmouseenter = () => { if ($("menu").getBoundingClientRect().right + 190 <= innerWidth - 4) open(); };
      b.onclick = open;
      b.onkeydown = (e) => { if (e.key === "ArrowRight") { e.preventDefault(); open(); $("submenu")?.querySelector(".mi")?.focus(); } };
    } else {
      b.onclick = () => { if (!o.keep) hideMenu(); fn(); };
      if (!nested) b.onmouseenter = () => closeSub();
    }
    return b;
  }));
}

function zoomRow() {
  const row = el("div", "mzoom");
  const level = S && S.nav ? S.nav.zoom || 0 : 0;
  const pct = Math.round(Math.pow(1.2, level) * 100);
  const mk = (ic, cmd, title) => { const b = el("button"); b.title = title; b.append(icon(ic, "sm")); b.onclick = (e) => { e.stopPropagation(); api(cmd); setTimeout(() => { const p = row.querySelector(".pct"); if (p && S && S.nav) p.textContent = Math.round(Math.pow(1.2, S.nav.zoom || 0) * 100) + "%"; }, 120); }; return b; };
  const p = el("span", "pct", pct + "%");
  p.title = "Reset zoom (Ctrl+0)";
  p.onclick = () => api("zoom_reset");
  row.append(el("span", "lbl", "Zoom"), mk("minus", "zoom_out", "Zoom out (Ctrl+-)"), p, mk("plus", "zoom_in", "Zoom in (Ctrl+=)"));
  return row;
}

let menuStack = [];
function openSub(anchor, items) {
  closeSub();
  // The sidebar view is narrow: when the submenu cannot open beside the
  // menu, it replaces the menu's items (with a Back row).
  const box = $("menu").getBoundingClientRect();
  if (box.right + 190 > innerWidth - 4) {
    const parent = [...$("menu").children];
    menuStack.push(parent);
    menuItems($("menu"), [["Back", () => { const prev = menuStack.pop(); if (prev) { $("menu").replaceChildren(...prev); $("menu").querySelector(".mi")?.focus(); } }, "caret-left", { keep: true }], "-", ...items], false);
    $("menu").querySelector(".mi")?.focus();
    return;
  }
  anchor.classList.add("open");
  const m = el("div");
  m.id = "submenu";
  m.setAttribute("role", "menu");
  menuItems(m, items, true);
  document.body.append(m);
  const r = anchor.getBoundingClientRect();
  const w = m.getBoundingClientRect();
  let left = r.right + 4;
  if (left + w.width > innerWidth - 4) left = Math.max(4, r.left - w.width - 4);
  m.style.left = left + "px";
  m.style.top = Math.max(6, Math.min(r.top - 5, innerHeight - w.height - 6)) + "px";
  m.addEventListener("keydown", (e) => {
    const items = [...m.querySelectorAll(".mi")];
    const i = items.indexOf(document.activeElement);
    if (e.key === "ArrowDown") { e.preventDefault(); items[(i + 1) % items.length].focus(); }
    if (e.key === "ArrowUp") { e.preventDefault(); items[(i - 1 + items.length) % items.length].focus(); }
    if (e.key === "ArrowLeft" || e.key === "Escape") { e.preventDefault(); closeSub(); anchor.focus(); }
  });
}
function closeSub() {
  $("submenu")?.remove();
  for (const o of $("menu").querySelectorAll(".mi.open")) o.classList.remove("open");
}

function showMenu(items, x, y) {
  const m = $("menu");
  menuStack = [];
  closeSub();
  menuItems(m, items, false);
  m.hidden = false;
  m.style.animation = "none";
  void m.offsetWidth;
  m.style.animation = "";
  const r = m.getBoundingClientRect();
  const left = Math.min(x, innerWidth - r.width - 6);
  const top = y + r.height > innerHeight - 6 ? Math.max(6, y - r.height) : y;
  m.style.left = Math.max(6, left) + "px";
  m.style.top = Math.max(6, top) + "px";
  m.style.transformOrigin = top < y ? "bottom left" : "top left";
  const first = m.querySelector(".mi");
  if (first) first.focus();
}

function hideMenu() { $("menu").hidden = true; closeSub(); }

$("menu").addEventListener("keydown", (e) => {
  const items = [...$("menu").querySelectorAll(".mi")];
  const i = items.indexOf(document.activeElement);
  if (e.key === "ArrowDown") { e.preventDefault(); items[(i + 1) % items.length].focus(); }
  if (e.key === "ArrowUp") { e.preventDefault(); items[(i - 1 + items.length) % items.length].focus(); }
});

function spaceTabs() {
  const ws = S.workspaces.find((w) => w.id === S.current) || S.workspaces[0];
  return { ws, list: [...ws.pinned, ...(ws.folders || []).flatMap((f) => f.tabs), ...ws.tabs] };
}

function tabMenu(tab, section, x, y) {
  const { ws, list } = spaceTabs();
  const items = [];
  const others = S.workspaces.filter((w) => w.id !== S.current);
  const idx = ws.tabs.findIndex((t) => t.id === tab.id);
  const below = idx >= 0 ? ws.tabs.slice(idx + 1) : [];
  const rest = section === "essential" ? [] : list.filter((t) => t.id !== tab.id && !ws.pinned.some((p) => p.id === t.id));
  const dups = list.filter((t, i) => list.findIndex((u) => u.url === t.url) !== i);
  const essCount = S.essentials.length;
  items.push(["New tab", () => api("new_tab"), "plus", { kbd: "Ctrl+T" }]);
  if (S.active && S.active !== tab.id) items.push(["Split with current tab", () => api("split", { tabs: [S.active, tab.id] }), "columns"]);
  else items.push(["Add split view…", () => splitMenu($("split")), "columns"]);
  items.push("-");
  items.push(["Reload tab", () => api("reload", { tab: tab.id }), "arrow-clockwise", { kbd: tab.id === S.active ? "Ctrl+R" : "" }]);
  items.push([tab.muted ? "Unmute tab" : "Mute tab", () => api("media_mute", { tab: tab.id }), tab.muted ? "speaker-high" : "speaker-slash"]);
  items.push([section === "essential" ? "Remove from Essentials" : `Add to Essentials (${essCount}/12)`, () => api("toggle_essential", { tab: tab.id }), "star",
    { disabled: section !== "essential" && essCount >= 12 }]);
  items.push("-");
  items.push(["Change label…", () => renameTab(tab), "pencil-simple", { kbd: "F2" }]);
  if (section !== "essential") items.push([section === "pinned" ? "Unpin tab" : "Pin tab", () => api("toggle_pin", { tab: tab.id }), section === "pinned" ? "push-pin-slash" : "push-pin", { kbd: "Ctrl+D" }]);
  if (tab.pinned_url && tab.pinned_url !== tab.url) items.push(["Reset to pinned page", () => api("reset_pinned", { tab: tab.id }), "arrow-counter-clockwise"]);
  if (tab.id !== S.active && tab.lifecycle !== "discarded") items.push(["Unload tab", () => api("sleep_tab", { tab: tab.id }), "moon"]);
  items.push(["Duplicate tab", () => api("open_url", { url: tab.url, new_tab: true }), "copy"]);
  if ((S.profiles || []).length && /^https?:/.test(tab.url || "") && !S.private) {
    const sub = [["Default", () => api("open_in_profile", { url: tab.url, profile: "" }), "user-circle"]];
    for (const p of S.profiles) sub.push([p.name, () => api("open_in_profile", { url: tab.url, profile: p.id }), null, { glyph: p.icon }]);
    items.push(["Open in profile", null, "users", { sub }]);
  }
  if (/^https?:/.test(tab.url || "")) items.push(["Open in private window", () => api("new_private_window", { url: tab.url }), "eye-slash"]);
  items.push("-");
  items.push(["Bookmark tab", () => api("bookmark_toggle", { tab: tab.id }), "star", { kbd: tab.id === S.active ? "Ctrl+Shift+D" : "" }]);
  const move = [];
  if (others.length) { move.push({ head: "Space" }); for (const w of others) move.push([w.name, () => api("move_to_workspace", { tab: tab.id, workspace: w.id }), null, { glyph: w.icon }]); }
  const folders = ws.folders || [];
  if (folders.length) { move.push({ head: "Folder" }); for (const f of folders) move.push([f.name, () => api("move_to_folder", { tab: tab.id, folder: f.id }), "folder-simple"]); }
  if (move.length) move.push("-");
  move.push(["New folder with this tab", () => ask("Folder name", "Folder", "new_folder", { tab: tab.id }), "folder-open"]);
  items.push(["Move tab", null, "arrows-left-right", { sub: move }]);
  items.push(["Share", null, "export", { sub: [
    ["Share…", () => api("share", { tab: tab.id }), "share-network"],
    ["Copy link", () => api("copy_url", { tab: tab.id }), "link-simple", { kbd: "Ctrl+Shift+C" }],
    ["Copy as Markdown", () => api("copy_url_markdown", { tab: tab.id }), "copy"],
    ["Send by email", () => api("share_email", { tab: tab.id }), "envelope-simple"],
  ] }]);
  if (tab.id === S.active) items.push(["Boost this site…", () => api("boost_site"), "magic-wand"]);
  items.push("-");
  items.push(["Close tab", () => api("close_tab", { tab: tab.id }), "x", { kbd: "Ctrl+W" }]);
  items.push([`Close duplicate tabs${dups.length ? ` (${dups.length})` : ""}`, () => { for (const t of dups) api("close_tab", { tab: t.id }); }, "copy", { disabled: !dups.length }]);
  items.push(["Close multiple tabs", null, "broom", { sub: [
    [`Close tabs below (${below.length})`, () => { for (const t of below) api("close_tab", { tab: t.id }); }, "arrow-down", { disabled: !below.length }],
    [`Close other tabs (${rest.length})`, () => { for (const t of rest) api("close_tab", { tab: t.id }); }, "x-circle", { disabled: !rest.length }],
    ["Close all unpinned tabs", () => api("close_unpinned"), "broom"],
  ] }]);
  items.push(["Reopen closed tab", () => api("reopen_closed_tab"), "arrow-counter-clockwise", { kbd: "Ctrl+Shift+T", disabled: !S.closed }]);
  items.push("-");
  items.push([S.route ? "Remove route for domain" : "Add route for domain", () => api(S.route ? "unroute_site" : "route_site"), "path"]);
  showMenu(items, x, y);
}

// App menu (⋯ in the title bar).
function appMenu(anchor) {
  const r = anchor.getBoundingClientRect();
  const P = S && S.prefs || {};
  showMenu([
    ["New tab", () => api("new_tab"), "plus", { kbd: "Ctrl+T" }],
    ["New window", () => api("new_window"), "app-window", { kbd: "Ctrl+N" }],
    ["New private window", () => api("new_private_window"), "eye-slash", { kbd: "Ctrl+Shift+N" }],
    ["New space", () => ask("Space name", "Space", "new_workspace"), "squares-four"],
    "-",
    ["History", null, "clock-counter-clockwise", { sub: [
      ["Show history", () => api("show_history"), "clock-counter-clockwise", { kbd: "Ctrl+H" }],
      ["Library", () => api("open_library"), "books", { kbd: "Ctrl+Shift+O" }],
      ["Reopen closed tab", () => api("reopen_closed_tab"), "arrow-counter-clockwise", { kbd: "Ctrl+Shift+T", disabled: !(S && S.closed) }],
      "-",
      ["Clear browsing history…", () => api("open_settings", { pane: "privacy" }), "broom"],
    ] }],
    ["Bookmarks", null, "bookmarks-simple", { sub: [
      ["Bookmark this page", () => api("bookmark_toggle"), "star", { kbd: "Ctrl+Shift+D" }],
      ["Show bookmarks bar", () => api("toggle_bookmarks_bar"), "bookmark-simple", { check: P.bookmarks_bar !== false, kbd: "Ctrl+Shift+L" }],
      ["All bookmarks", () => api("bookmark_folder", { id: 0 }), "magnifying-glass"],
      ["Manage bookmarks", () => api("open_library"), "books"],
      "-",
      ["Import from another browser…", () => api("import_browser"), "tray-arrow-down"],
    ] }],
    ["Downloads", () => api("open_library"), "download-simple"],
    ["Work", () => api("open_work"), "tree-structure", { kbd: "Ctrl+Shift+J" }],
    ["Notes, tasks & focus", null, "notepad", { sub: [
      ["Notes", () => api("open_hub", { pane: "notes" }), "notepad", { kbd: "Ctrl+Alt+N" }],
      ["Tasks", () => api("open_hub", { pane: "tasks" }), "check-square"],
      ["Focus & time", () => api("open_hub", { pane: "focus" }), "timer"],
      ["Start page", () => api("new_tab"), "sun-horizon"],
    ] }],
    "-",
    ["Find in page…", () => api("find"), "magnifying-glass", { kbd: "Ctrl+F" }],
    ["Reader view", () => api("reader_view"), "book-open", { kbd: "Ctrl+Alt+R" }],
    ["Print…", () => api("print"), "printer", { kbd: "Ctrl+P" }],
    ["Save page as…", () => api("save_page"), "download-simple", { kbd: "Ctrl+S" }],
    ["Save screenshot", () => api("screenshot"), "camera"],
    ["Share page…", () => api("share"), "export"],
    { zoom: true },
    "-",
    ["Settings", () => api("open_settings"), "gear-six", { kbd: "Ctrl+," }],
    ["More tools", null, "wrench", { sub: [
      ["Boost this site", () => api("boost_site"), "magic-wand", { kbd: "Ctrl+Shift+B" }],
      ["Mods", () => api("open_settings_mods"), "puzzle-piece"],
      ["Keyboard shortcuts", () => api("open_settings_shortcuts"), "keyboard"],
      ["Space theme…", () => openThemePicker(), "palette"],
      ["Developer tools", () => api("devtools"), "terminal-window", { kbd: "F12" }],
    ] }],
    ["Welcome tour", () => api("open_welcome"), "sparkle"],
    "-",
    ["Close window", () => api("window_close"), "x"],
  ], Math.max(6, r.right - 230), r.bottom + 4);
}

// Text input goes through the floating bar ("ask" mode): JS dialogs are
// not available in dsurf's UI views.
function ask(label, value, cmd, args = {}) {
  api("ask", { label, value, then: cmd, args });
}

function renameTab(tab) {
  ask("Tab name (empty = page title)", tab.renamed ? tab.title : "", "rename_tab", { tab: tab.id });
}

function profileItems(w) {
  const items = [{ head: "Profile" }, ["Default", () => api("set_workspace_profile", { workspace: w.id, profile: "" }), "user-circle", { check: !w.profile }]];
  for (const p of S.profiles || []) {
    items.push([p.name, () => api("set_workspace_profile", { workspace: w.id, profile: p.id }), null, { check: w.profile === p.id, glyph: p.icon }]);
  }
  items.push(["Manage profiles…", () => api("open_settings", { pane: "profiles" }), "users"]);
  return items;
}

function folderMenu(f, x, y) {
  showMenu([
    ["Rename folder…", () => ask("Folder name", f.name, "rename_folder", { folder: f.id }), "pencil-simple"],
    ["Delete folder (keeps tabs)", () => api("delete_folder", { folder: f.id }), "trash", { danger: true }],
  ], x, y);
}

function wsMenu(w, x, y) {
  showMenu([
    ["Rename…", () => ask("Space name", w.name, "rename_workspace", { workspace: w.id }), "pencil-simple"],
    ["Change icon…", () => openIconPicker(w), "smiley"],
    ["Theme…", () => { if (w.id !== S.current) api("switch_workspace", { workspace: w.id }); openThemePicker(w.id); }, "palette"],
    "-",
    ...profileItems(w),
    "-",
    ["Close unpinned tabs", () => { api("switch_workspace", { workspace: w.id }); api("close_unpinned"); }, "broom"],
    ["Put space to sleep", () => { api("switch_workspace", { workspace: w.id }); api("unload_workspace"); }, "moon"],
    ["Delete space (closes its tabs)", () => api("delete_workspace", { workspace: w.id }), "trash", { danger: true }],
  ], x, y);
}

// ---------------------------------------------------------------- space icon picker

let iconFor = null;
function openIconPicker(w) {
  iconFor = w.id;
  closeThemePicker();
  $("icon-grid").replaceChildren(...dsurfIcons.SPACE.map((n) => {
    const b = el("button");
    b.append(icon(n));
    b.title = n.replace(/-/g, " ");
    b.setAttribute("aria-pressed", String(w.icon === "ph:" + n));
    b.onclick = () => setSpaceIcon("ph:" + n);
    return b;
  }));
  $("icon-text").value = w.icon.startsWith("ph:") ? "" : w.icon;
  $("icon-panel").hidden = false;
  const cur = $("icon-grid").querySelector('[aria-pressed="true"]');
  if (cur) cur.scrollIntoView({ block: "nearest" });
}
function setSpaceIcon(v) {
  if (iconFor === null || !v) return;
  api("set_workspace_icon", { workspace: iconFor, text: v });
  closeIconPicker();
}
function closeIconPicker() { $("icon-panel").hidden = true; iconFor = null; }
$("icon-close").onclick = closeIconPicker;
$("icon-use").onclick = () => setSpaceIcon($("icon-text").value.trim());
$("icon-text").addEventListener("keydown", (e) => { if (e.key === "Enter") setSpaceIcon($("icon-text").value.trim()); });

// ---------------------------------------------------------------- sidebar resize
// Drag the inner edge; the width follows live and is saved on release.
(() => {
  const r = $("resizer");
  let start = null;
  let pending = 0;
  let raf = 0;
  const width = (e) => {
    const dx = e.screenX - start.x;
    return Math.round(Math.min(420, Math.max(200, start.w + (S && S.sidebar_right ? -dx : dx))));
  };
  r.addEventListener("pointerdown", (e) => {
    if (e.button !== 0) return;
    e.preventDefault();
    start = { x: e.screenX, w: innerWidth };
    r.setPointerCapture(e.pointerId);
    r.classList.add("drag");
    document.body.classList.add("resizing");
  });
  r.addEventListener("pointermove", (e) => {
    if (!start) return;
    pending = width(e);
    if (!raf) raf = requestAnimationFrame(() => { raf = 0; api("sidebar_drag", { width: pending }); });
  });
  const end = (e) => {
    if (!start) return;
    const w = width(e);
    start = null;
    r.classList.remove("drag");
    document.body.classList.remove("resizing");
    api("pref_set", { patch: { sidebar_width: w } });
  };
  r.addEventListener("pointerup", end);
  r.addEventListener("pointercancel", end);
  r.addEventListener("dblclick", () => api("pref_set", { patch: { sidebar_width: 264 } }));
})();

// ---------------------------------------------------------------- wiring

$("address").onclick = (e) => {
  if (e.target.closest("#lock") && S && S.nav && /^https?:/.test(S.nav.url || "")) { e.stopPropagation(); openSitePanel(); return; }
  api("focus_address");
};
$("app-btn").onclick = (e) => appMenu(e.currentTarget);
function openSitePanel() {
  const p = $("shields-panel");
  p.hidden = !p.hidden;
}
$("sa-bookmark").onclick = () => api("bookmark_toggle");
$("sa-boost").onclick = () => { $("shields-panel").hidden = true; api("boost_site"); };
$("sa-shot").onclick = () => { $("shields-panel").hidden = true; api("screenshot"); };
$("sa-share").onclick = () => { $("shields-panel").hidden = true; api("share"); };
$("site-more").onclick = (e) => {
  const r = e.currentTarget.getBoundingClientRect();
  showMenu([
    [S.route ? `Stop opening this site in ${S.route}` : "Always open this site in this space", () => api(S.route ? "unroute_site" : "route_site"), "path"],
    ["Copy link", () => api("copy_url"), "link-simple"],
    ["Zap an element", () => api("zap"), "cursor-click"],
    ["Forget saved login for this site", () => api("vault_forget"), "key"],
    ["Shields settings", () => api("open_settings", { pane: "privacy" }), "shield-check"],
  ], r.left, r.bottom + 4);
};
$("bookmark").onclick = () => api("bookmark_toggle");
$("share-btn").onclick = () => api("share");
$("settings-btn").onclick = () => api("open_settings");
$("library-btn").onclick = () => api("open_library");
$("work-btn").onclick = () => api("open_work");
$("hub-btn").onclick = () => api("open_hub");
$("win-min").onclick = () => api("window_minimize");
$("win-max").onclick = () => api("window_maximize");
$("win-close").onclick = () => api("window_close");
$("titlebar").addEventListener("dblclick", (e) => {
  if (!e.target.closest("button")) api("window_maximize");
});
$("back").onclick = () => api("back");
$("zap-btn").onclick = () => api("zap");
$("zap-clear").onclick = () => api("shields_clear_zaps");
$("glance-open").onclick = () => api("glance_expand");
$("glance-split").onclick = () => api("glance_split");
$("glance-close").onclick = () => api("glance_close");
let toastTimer = null;
$("forward").onclick = () => api("forward");
$("reload").onclick = () => api(S && S.nav && S.nav.loading ? "stop" : "reload");
$("compact").onclick = () => api("toggle_compact");
$("split").onclick = (e) => splitMenu(e.currentTarget);

// Split view: pick which tab goes beside the current one (Zen-style), or
// change the layout / add a pane / unsplit when already split.
function splitMenu(anchor) {
  if (!S) return;
  const ws = S.workspaces.find((w) => w.id === S.current) || S.workspaces[0];
  const all = [...S.essentials, ...ws.pinned, ...(ws.folders || []).flatMap((f) => f.tabs), ...ws.tabs];
  const r = anchor.getBoundingClientRect();
  const items = [];
  if (S.split.length) {
    items.push({ head: "Layout" });
    items.push(["Side by side", () => api("split_layout_vertical"), "columns", { check: S.split_layout === "vertical" }]);
    items.push(["Stacked", () => api("split_layout_horizontal"), "rows", { check: S.split_layout === "horizontal" }]);
    items.push(["Grid", () => api("split_layout_grid"), "squares-four", { check: S.split_layout === "grid" }]);
    const rest = all.filter((t) => !S.split.includes(t.id));
    if (S.split.length < 4 && rest.length) {
      items.push("-", { head: "Add a pane" });
      for (const t of rest.slice(0, 12)) items.push([label(t), () => api("split", { tabs: [...S.split, t.id] }), null, { tab: t }]);
    }
    items.push("-", ["Close split view", () => api("unsplit"), "x"]);
  } else {
    const rest = all.filter((t) => t.id !== S.active);
    if (!rest.length) { dsurf.toast("Open another tab to split with"); return; }
    items.push({ head: "Split with…" });
    for (const t of rest.slice(0, 14)) items.push([label(t), () => api("split", { tabs: [S.active, t.id] }), null, { tab: t }]);
  }
  showMenu(items, r.left, r.bottom + 4);
}
$("new-tab").onclick = () => api("new_tab");
$("add-ws").onclick = () => ask("Space name", "Space", "new_workspace");
$("shields").onclick = () => { $("shields-panel").hidden = !$("shields-panel").hidden; };
$("shields-close").onclick = () => { $("shields-panel").hidden = true; };
for (const b of $("shields-modes").children) {
  b.onclick = () => api("shields_site", { mode: b.dataset.mode });
}

function findSend(next, forward = true) {
  api("find", { text: $("find").value, next, forward });
}
$("find").addEventListener("input", () => findSend(false));
$("find").addEventListener("keydown", (e) => {
  if (e.key === "Enter") { findSend(true, !e.shiftKey); e.preventDefault(); }
  if (e.key === "Escape") closeFind();
});
$("find-next").onclick = () => findSend(true, true);
$("find-prev").onclick = () => findSend(true, false);
$("find-close").onclick = () => closeFind();
function closeFind() {
  $("find-bar").hidden = true;
  api("find", { text: "" });
  api("focus_content");
}

document.addEventListener("mousedown", (e) => {
  if (!$("menu").contains(e.target) && !e.target.closest("#submenu")) hideMenu();
  if (!$("theme-panel").hidden && !$("theme-panel").contains(e.target) && !e.target.closest("#menu")) closeThemePicker();
  if (!$("icon-panel").hidden && !$("icon-panel").contains(e.target) && !e.target.closest("#menu")) closeIconPicker();
  if (!$("shields-panel").hidden && !$("shields-panel").contains(e.target) && !e.target.closest("#shields") && !e.target.closest("#lock") && !e.target.closest("#menu")) $("shields-panel").hidden = true;
});
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") { hideMenu(); closeIconPicker(); $("shields-panel").hidden = true; }
});

// ---------------------------------------------------------------- browser → UI

window.dsurf = {
  update(state) {
    S = state;
    render();
  },
  toast(msg) {
    const t = $("toast");
    t.replaceChildren(icon(/remov|forgot|clear|cancel/i.test(msg) ? "info" : "check-circle", "sm"), el("span", "", msg));
    t.classList.remove("out");
    t.hidden = false;
    t.style.animation = "none";
    void t.offsetWidth;
    t.style.animation = "";
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      t.classList.add("out");
      toastTimer = setTimeout(() => { t.hidden = true; t.classList.remove("out"); }, 200);
    }, 2600);
  },
  find() {
    $("find-bar").hidden = false;
    $("find").focus();
    $("find").select();
  },
  doorbell(client, exe) {
    $("doorbell-text").textContent =
      `"${client}" wants to control dsurf through MCP.` + (exe ? `\nProgram: ${exe}` : "\nProgram: unknown (cannot be always-allowed)") +
      `\nIt works in a separate agent window with its own cookies and cannot see your tabs.`;
    $("doorbell-always").hidden = !exe;
    // Which logins the client gets (Settings › AI Agent keeps the choice).
    const sel = $("doorbell-profile");
    const cur = (S && S.prefs && S.prefs.agent_profile) || "agent";
    const opts = [["agent", "Separate agent window (safest)"], ["window", "My window (my logins)"], ["default", "Separate window, my logins"],
      ...((S && S.profiles) || []).map((p) => [p.id, `${p.name} profile`])];
    sel.replaceChildren(...opts.map(([v, t]) => { const o = el("option", "", t); o.value = v; o.selected = v === cur; return o; }));
    $("doorbell").hidden = false;
    $("doorbell-deny").focus();
  },
};

$("agent-toggle").onclick = () => api("toggle_agent");
// Two-finger horizontal swipe on the sidebar switches spaces (Zen-style).
let swipe = 0;
let swipeAt = 0;
$("side").addEventListener("wheel", (e) => {
  if (Math.abs(e.deltaX) <= Math.abs(e.deltaY)) return;
  const now = performance.now();
  if (now - swipeAt > 400) swipe = 0;
  swipeAt = now;
  swipe += e.deltaX;
  if (Math.abs(swipe) > 140) {
    api(swipe > 0 ? "next_workspace" : "prev_workspace");
    swipe = 0;
    swipeAt = now + 600; // one switch per gesture
  }
}, { passive: true });
$("welcome-close").onclick = () => api("welcome_dismiss");
const answerDoorbell = (allow, always = false) => { $("doorbell").hidden = true; api("doorbell_answer", { allow, always, profile: $("doorbell-profile").value }); };
$("doorbell-allow").onclick = () => answerDoorbell(true);
$("doorbell-always").onclick = () => answerDoorbell(true, true);
$("doorbell-deny").onclick = () => answerDoorbell(false);

api("ready");

// ---------------------------------------------------------------- theme picker
// Zen-style: up to three colour dots on a wheel (angle = hue, distance =
// vividness), a harmony that derives the other dots from the first,
// opacity, grain texture and light/dark mode. Saved per space.

const ALGOS = [["floating", "Free"], ["complementary", "Complementary"], ["split", "Split"], ["analogous", "Analogous"], ["triadic", "Triadic"]];
const PRESETS = [
  { dots: [{ a: 255, d: 0.75 }], algo: "floating" },
  { dots: [{ a: 350, d: 0.7 }], algo: "floating" },
  { dots: [{ a: 150, d: 0.65 }], algo: "floating" },
  { dots: [{ a: 30, d: 0.8 }], algo: "floating" },
  { dots: [{ a: 200, d: 0.8 }], algo: "analogous" },
  { dots: [{ a: 280, d: 0.7 }], algo: "complementary" },
  { dots: [{ a: 10, d: 0.85 }, { a: 45, d: 0.7 }], algo: "floating" },
  { dots: [{ a: 170, d: 0.6 }], algo: "triadic" },
];
let TP = null; // { ws, theme }
let tpSend = null;

function defaultTheme(ws) {
  const rgb = dsurfTheme.hexToRgb(ws.color) || [124, 108, 240];
  const [r, g, b] = rgb.map((v) => v / 255);
  const max = Math.max(r, g, b), min = Math.min(r, g, b);
  let h = 0;
  if (max !== min) {
    const d = max - min;
    h = max === r ? ((g - b) / d) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
    h *= 60;
  }
  return { dots: [{ a: (h + 360) % 360, d: 0.75 }], algo: "floating", opacity: 0.35, texture: 0, mode: "auto" };
}

function openThemePicker(wsId) {
  const ws = S.workspaces.find((w) => w.id === (wsId || S.current));
  if (!ws) return;
  TP = { ws: ws.id, theme: Object.assign(defaultTheme(ws), dsurfTheme.parseTheme(ws) || {}) };
  $("theme-space").replaceChildren(glyph(ws.icon, "sm"), document.createTextNode(" " + ws.name));
  closeIconPicker();
  $("theme-panel").hidden = false;
  drawPicker();
}

function closeThemePicker() {
  $("theme-panel").hidden = true;
  TP = null;
}

function themeColors(t) {
  const mode = t.mode === "auto" ? (dsurfTheme.isDark() ? "dark" : "light") : t.mode;
  return dsurfTheme.harmonize(t.dots, t.algo).slice(0, 3).map((d) => dsurfTheme.dotColor(d, mode));
}

function sendTheme() {
  if (!TP) return;
  clearTimeout(tpSend);
  const t = TP.theme, ws = TP.ws;
  tpSend = setTimeout(() => api("space_theme", { workspace: ws, theme: t, color: themeColors(t)[0] }), 50);
}

function drawPicker() {
  if (!TP) return;
  const t = TP.theme;
  const pad = $("pad");
  pad.classList.toggle("dark", dsurfTheme.isDark());
  const all = dsurfTheme.harmonize(t.dots, t.algo).slice(0, 3);
  const colors = themeColors(t);
  pad.replaceChildren(...all.map((d, i) => {
    const dot = el("div", "dot" + (i === 0 ? " primary" : "") + (t.algo !== "floating" && i > 0 ? " derived" : ""));
    const rad = (d.a - 90) * Math.PI / 180; // 0° at the top
    dot.style.left = 50 + Math.cos(rad) * d.d * 50 + "%";
    dot.style.top = 50 + Math.sin(rad) * d.d * 50 + "%";
    dot.style.background = colors[i];
    dot.dataset.i = i;
    return dot;
  }));
  $("algos").replaceChildren(...ALGOS.map(([id, name]) => {
    const b = el("button", "", name);
    b.setAttribute("aria-pressed", String(t.algo === id));
    b.onclick = () => { t.algo = id; if (id !== "floating") t.dots = t.dots.slice(0, 1); drawPicker(); sendTheme(); };
    return b;
  }));
  const op = $("t-opacity"), tx = $("t-texture");
  op.value = Math.round(t.opacity * 100); op.style.setProperty("--fill", op.value + "%");
  tx.value = Math.round(t.texture * 100); tx.style.setProperty("--fill", tx.value + "%");
  for (const b of $("t-mode").children) b.setAttribute("aria-pressed", String(b.dataset.v === t.mode));
}

function padPoint(e) {
  const r = $("pad").getBoundingClientRect();
  const x = (e.clientX - r.left) / r.width * 2 - 1, y = (e.clientY - r.top) / r.height * 2 - 1;
  const d = Math.min(1, Math.hypot(x, y));
  const a = (Math.atan2(y, x) * 180 / Math.PI + 90 + 360) % 360;
  return { a, d };
}

let dragDot = -1;
$("pad").addEventListener("pointerdown", (e) => {
  if (!TP) return;
  const t = TP.theme;
  const hit = e.target.classList.contains("dot") ? Number(e.target.dataset.i) : -1;
  if (hit > 0 && t.algo !== "floating") return; // derived dots follow the first
  if (hit >= 0) {
    dragDot = hit;
  } else if (t.algo === "floating" && t.dots.length < 3) {
    t.dots.push(padPoint(e));
    dragDot = t.dots.length - 1;
  } else {
    dragDot = 0;
    t.dots[0] = padPoint(e);
  }
  $("pad").setPointerCapture(e.pointerId);
  drawPicker();
  sendTheme();
});
$("pad").addEventListener("pointermove", (e) => {
  if (!TP || dragDot < 0) return;
  TP.theme.dots[dragDot] = padPoint(e);
  drawPicker();
  sendTheme();
});
$("pad").addEventListener("pointerup", () => { dragDot = -1; });
$("pad").addEventListener("dblclick", (e) => {
  if (!TP || !e.target.classList.contains("dot")) return;
  const i = Number(e.target.dataset.i);
  if (i > 0 && TP.theme.algo === "floating") { TP.theme.dots.splice(i, 1); drawPicker(); sendTheme(); }
});
$("t-opacity").oninput = (e) => { if (TP) { TP.theme.opacity = e.target.value / 100; drawPicker(); sendTheme(); } };
$("t-texture").oninput = (e) => { if (TP) { TP.theme.texture = e.target.value / 100; drawPicker(); sendTheme(); } };
for (const b of $("t-mode").children) b.onclick = () => { if (TP) { TP.theme.mode = b.dataset.v; drawPicker(); sendTheme(); } };
$("presets").replaceChildren(...PRESETS.map((p) => {
  const b = el("button");
  const cols = dsurfTheme.harmonize(p.dots, p.algo).slice(0, 3).map((d) => dsurfTheme.dotColor(d, "light"));
  b.style.background = cols.length > 1 ? `linear-gradient(135deg, ${cols.join(", ")})` : cols[0];
  b.title = "Preset";
  b.onclick = () => { if (TP) { Object.assign(TP.theme, JSON.parse(JSON.stringify(p))); drawPicker(); sendTheme(); } };
  return b;
}));
$("t-reset").onclick = () => {
  if (!TP) return;
  const ws = S.workspaces.find((w) => w.id === TP.ws);
  TP.theme = defaultTheme(ws);
  drawPicker();
  sendTheme();
};
$("t-done").onclick = () => closeThemePicker();
document.addEventListener("keydown", (e) => { if (e.key === "Escape" && TP) closeThemePicker(); });
window.dsurf.themePicker = () => openThemePicker();
