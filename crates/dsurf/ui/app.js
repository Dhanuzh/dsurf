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

// dsurf's own pages shown as tabs (Settings, Library, Work).
const PAGE_TABS = { "settings.html": ["gear-six", "Settings"], "library.html": ["books", "Library"], "work.html": ["briefcase", "Work"], "agents.html": ["robot", "Agents"], "tasks.html": ["check-square", "Tasks"], "notes.html": ["notepad", "Notes"] };

function favicon(tab) {
  const f = el("span", "fav");
  const page = tab.page && PAGE_TABS[tab.page];
  if (page) {
    f.classList.add("img", "page");
    f.append(icon(page[0]));
    return f;
  }
  const src = faviconUrl(tab);
  if (src && !brokenIcons.has(src)) {
    f.classList.add("img");
    const img = el("img");
    img.decoding = "async";
    img.src = src;
    img.alt = "";
    img.onerror = () => { brokenIcons.add(src); img.remove(); f.classList.remove("img"); letterTile(f, tab); };
    f.append(img);
  } else if (!tab.url || tab.url === "about:blank") {
    f.classList.add("img");
    f.append(icon("globe-simple", "sm"));
  } else {
    letterTile(f, tab);
  }
  return f;
}

// No favicon: a tile in a colour picked from the site's name.
function letterTile(f, tab) {
  f.textContent = letter(tab);
  f.classList.add("letter");
  let host = "";
  try { host = new URL(tab.url).hostname.replace(/^www\./, ""); } catch {}
  let h = 0;
  for (const c of host) h = (h * 31 + c.charCodeAt(0)) >>> 0;
  f.style.setProperty("--lt-h", String(h % 360));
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
  // Nothing changed (same rows, same order, same content): only the
  // in-place updates. Most redraws are this, and the FLIP pass below
  // makes the page lay itself out twice.
  const live = [...box.children].filter((c) => !c.classList.contains("leave"));
  if (live.length === specs.length && specs.every((s, i) => {
    const c = rowCache.get(s.key);
    return c && c.sig === s.sig && live[i] === c.node;
  })) {
    for (const s of specs) if (s.update) s.update(rowCache.get(s.key).node);
    return;
  }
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
    tab.lifecycle, tab.playing, tab.muted, tab.renamed, tab.pinned_url].join("\u0001");
}

// ---------------------------------------------------------------- rendering

function tabRow(tab, section) {
  const b = el("div", "tab");
  b.setAttribute("role", "button");
  b.tabIndex = 0;
  b.dataset.id = tab.id;
  b.dataset.section = section;
  // Tooltip filled on hover: the blocked count changes many times a load,
  // and the row is not rebuilt for it.
  b.onmouseenter = () => {
    const t = (S.essentials || []).concat(...S.workspaces.map((w) => (w.tabs || []).concat(w.pinned || [], ...(w.folders || []).map((f) => f.tabs || []))))
      .find((x) => x && x.id === tab.id) || tab;
    b.title = `${label(t)}\n${t.url}` + (t.blocked ? `\n${t.blocked} requests blocked` : "") +
      (t.lifecycle !== "active" ? `\n(${t.lifecycle === "discarded" ? "asleep" : t.lifecycle})` : "");
  };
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
  b.ondragend = (e) => {
    b.classList.remove("dragging");
    // Dropped outside the sidebar, on a page: split with it. Pages also
    // see the drop, but not on every platform.
    if (e.dataTransfer.dropEffect === "none" && (e.screenX || e.screenY) &&
        (e.clientX < 0 || e.clientY < 0 || e.clientX > innerWidth || e.clientY > innerHeight)) {
      api("drop_tab_at", { tab: tab.id, x: e.screenX, y: e.screenY });
    }
  };
  // Upper third: drop before this tab (reorder). Middle: group with it.
  const into = (e) => {
    if (section === "pinned" || section === "essential") return false;
    const r = b.getBoundingClientRect();
    return e.clientY > r.top + r.height / 3;
  };
  b.ondragover = (e) => {
    e.preventDefault();
    const g = into(e);
    b.classList.toggle("drop-into", g);
    b.classList.toggle("drop-before", !g);
  };
  b.ondragleave = () => b.classList.remove("drop-before", "drop-into");
  b.ondrop = (e) => {
    e.preventDefault();
    const g = b.classList.contains("drop-into");
    b.classList.remove("drop-before", "drop-into");
    const id = Number(e.dataTransfer.getData("text/dsurf-tab"));
    if (!id || id === tab.id) return;
    if (g) { api("group_tabs", { tab: tab.id, other: id }); return; }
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
  // Floating over the page (compact mode): glass cannot blur the page under
  // it, so the sidebar turns a solid dark there.
  document.body.classList.toggle("floating", !!S.compact);
  document.body.classList.toggle("narrow", !!(S.prefs && S.prefs.sidebar_narrow) && !(S.compact && S.peeking));
  document.body.classList.toggle("right", !!S.sidebar_right);
  document.body.classList.toggle("private", !!S.private);
  document.body.classList.toggle("little", !!S.little);
  $("little-expand").hidden = !S.little;
  // The bookmarks bar carries the window buttons when it is on (it stays
  // over full-page panels too), so the sidebar drops its own then.
  document.body.classList.toggle("topbar", S.little || !S.prefs || S.prefs.bookmarks_bar !== false);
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
  $("ext-btn").hidden = !(S.extensions && S.extensions.length);
  const hasPage = !!(nav && /^https?:|^file:/.test(nav.url || ""));
  $("address-row").classList.toggle("has-page", hasPage);
  text($("domain"), !hasPage ? "Enter an address" : nav && nav.url && nav.url !== "about:blank"
    ? (P.domain_only === false && !nav.url.startsWith(location.origin + "/") ? nav.url.replace(/^https?:\/\//, "") : domainOf(nav.url))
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
  $("bookmark").title = nav && nav.bookmarked ? "Remove bookmark (Ctrl+D)" : "Bookmark this page (Ctrl+D)";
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
    setIcon($("shields"), off ? "shield-slash" : "shield-check", "sm");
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
  const pillFrom = pillStart();
  const q = tabFilter.trim().toLowerCase();
  const hit = (t) => !q || `${label(t)} ${t.url}`.toLowerCase().includes(q);
  const pinned = ws.pinned.map((t) => ({ key: "t" + t.id, sig: tabSig(t, "pinned"), make: () => tabRow(t, "pinned"), leave: true, update: loadingOf(t) }));
  for (const f0 of ws.folders || []) {
    // While searching, a folder with a match shows open.
    const f = q && f0.tabs.some(hit) ? { ...f0, collapsed: false } : f0;
    const count = f.feed ? (f.items || []).length : f.tabs.length;
    pinned.push({
      key: "f" + f.id,
      sig: [f.name, f.collapsed, count, f.feed, f.icon].join("|"),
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
  // Quick access: running agents, tasks due today or overdue.
  const running = (S.tasks || []).filter((t) => t.status === "running" || t.status === "waiting").length;
  $("agents-badge").hidden = !running;
  text($("agents-badge"), String(running));
  $("agents-btn").classList.toggle("live", running > 0);
  const working = S.dock === "work.html" || S.active_page === "work.html";
  $("mode-browse").setAttribute("aria-pressed", String(!working));
  $("mode-work").setAttribute("aria-pressed", String(working));
  for (const [id, page] of [["agents-btn", "agents.html"], ["tasks-btn", "tasks.html"], ["notes-btn", "notes.html"], ["library-btn", "library.html"]]) {
    $(id).classList.toggle("on", S.dock === page || S.active_page === page);
  }
  const cw = S.workspaces.find((w) => w.id === S.current) || S.workspaces[0];
  const prof = profileOf(cw);
  const pkey = prof ? prof.id + prof.icon + prof.name : "default";
  if ($("profile-btn").dataset.k !== pkey) {
    $("profile-btn").dataset.k = pkey;
    $("profile-btn").replaceChildren(prof ? glyph(prof.icon) : icon("user-circle"));
    $("profile-btn").title = prof ? `Profile: ${prof.name} (this space's logins, cookies and history)` : "Profile: Default · click to change this space's profile";
  }
  // Passwords: "Save login?" after a sign-in, else "Fill saved login".
  const pw = S.passwords || {};
  const card = $("pw-card");
  if (pw.offer) {
    const k = "o|" + pw.offer.site + "|" + pw.offer.user;
    if (card.dataset.k !== k) {
      card.dataset.k = k;
      text($("pw-title"), pw.offer.update ? "Update saved login?" : "Save login?");
      text($("pw-text"), `${pw.offer.user || "Password"} on ${pw.offer.site}`);
      $("pw-text").prepend(siteIcon(pw.offer.site));
      text($("pw-yes"), pw.offer.update ? "Update" : "Save");
      $("pw-never").hidden = false;
      $("pw-yes").onclick = () => api("pw_save");
      $("pw-never").onclick = () => api("pw_never");
      $("pw-x").onclick = () => api("pw_dismiss");
      card.hidden = false;
    }
  } else if (pw.fill) {
    const k = "f|" + pw.fill.site + "|" + S.active;
    if (card.dataset.k !== k) {
      card.dataset.k = k;
      text($("pw-title"), "Saved login");
      text($("pw-text"), `${pw.fill.user || "Your login"} on ${pw.fill.site}`);
      $("pw-text").prepend(siteIcon(pw.fill.site));
      text($("pw-yes"), "Fill");
      $("pw-never").hidden = true;
      $("pw-yes").onclick = () => api("pw_fill");
      $("pw-x").onclick = () => api("pw_fill_dismiss");
      card.hidden = false;
    }
  } else if (!card.hidden) {
    card.hidden = true;
    card.dataset.k = "";
  }
  // A background task or Work helper waits for an OK: ask right here.
  const waiting = (S.tasks || []).filter((t) => t.approval);
  const ap = $("approve");
  const ext = S.ext_approval;
  if (ext) {
    // A connected tool (dcode-ai…) asks before a risky step.
    const key = "ext|" + ext.why;
    if (ap.dataset.k !== key) {
      ap.dataset.k = key;
      text($("approve-task"), ext.who);
      text($("approve-why"), ext.why);
      text($("approve-n"), "");
      $("approve-watch").hidden = true;
      const answer = (allow) => { ap.hidden = true; ap.dataset.k = ""; api("agent_approve", { allow }); };
      $("approve-yes").onclick = () => answer(true);
      $("approve-no").onclick = () => answer(false);
      ap.hidden = false;
      $("approve-yes").focus();
      if (S.compact && !S.peeking) api("peek");
    }
  } else if (waiting.length) {
    $("approve-watch").hidden = false;
    const t = waiting[0];
    const key = t.id + "|" + t.approval;
    if (ap.dataset.k !== key) {
      ap.dataset.k = key;
      text($("approve-task"), t.goal);
      text($("approve-why"), t.approval);
      text($("approve-n"), waiting.length > 1 ? `1 of ${waiting.length}` : "");
      $("approve-yes").onclick = () => { ap.hidden = true; ap.dataset.k = ""; api("task_approve", { task: t.id, allow: true }); };
      $("approve-no").onclick = () => { ap.hidden = true; ap.dataset.k = ""; api("task_approve", { task: t.id, allow: false }); };
      $("approve-always").hidden = !t.approval_always;
      $("approve-always").onclick = () => { ap.hidden = true; ap.dataset.k = ""; api("task_approve", { task: t.id, allow: true, always: true }); };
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
  if (S.glance) {
    text($("glance-title"), S.glance.title || domainOf(S.glance.url));
    const gh = domainOf(S.glance.url);
    if ($("glance-fav").dataset.h !== gh) { $("glance-fav").dataset.h = gh; $("glance-fav").replaceChildren(siteIcon(gh)); }
  }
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
  applyTabFilter(ws, q, hit);
  pillGlide(pillFrom);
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
  fic.append(f.icon ? glyph(f.icon, "sm") : icon(isShared(f) ? "share-network" : f.feed ? "rss" : f.collapsed ? "folder-simple" : "folder-open", "sm"));
  head.append(chev, fic, el("span", "", f.name), el("span", "grow"), el("span", "muted", String(count)));
  if (f.feed) head.title = isShared(f) ? "Shared folder: " + decodeURIComponent(f.feed.replace(/^file:\/+/, "")) : f.feed;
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
    e.stopPropagation();
    const id = Number(e.dataTransfer.getData("text/dsurf-tab"));
    if (id) { api("move_to_folder", { tab: id, folder: f.id }); return; }
    // A link dragged from a page: it opens in this folder (a shared folder
    // keeps it as a link everyone sees).
    const url = droppedUrl(e.dataTransfer);
    if (url && isShared(f)) api("shared_add", { url, folder: f.id, title: droppedTitle(e.dataTransfer) });
    else if (url) api("drop_link", { url, folder: f.id, title: droppedTitle(e.dataTransfer) });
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
      fav.append(icon(isShared(f) ? "link-simple" : "rss", "xs"));
      row.append(fav, el("span", "title", it.title));
      row.onclick = () => api("navigate", { text: it.url, new_tab: true });
      if (isShared(f)) row.oncontextmenu = (e) => { e.preventDefault(); showMenu([
        ["Open", () => api("navigate", { text: it.url, new_tab: true }), "arrow-square-out"],
        ["Remove from the shared folder", () => api("shared_remove", { folder: f.id, url: it.url }), "trash", { danger: true }],
      ], e.clientX, e.clientY); };
      box.append(row);
    }
    if (f.feed && !(f.items || []).length) box.append(el("div", "muted", isShared(f) ? "Empty: drop links here" : "Loading feed…"));
  }
  outer.append(box);
  return outer;
}

function mediaCard(t) {
  const c = el("div", "media-card" + (t.playing ? "" : " paused"));
  const eq = el("span", "eq");
  eq.append(el("i"), el("i"), el("i"));
  // Now playing from the page's Media Session: artwork, title, artist.
  const np = t.np && (t.np.title || t.np.artist) ? t.np : null;
  let pic = favicon(t);
  if (np && np.art) {
    const img = el("img", "art");
    img.alt = "";
    img.referrerPolicy = "no-referrer";
    img.onerror = () => img.replaceWith(favicon(t));
    img.src = np.art;
    pic = img;
  }
  const tt = el("span", "t");
  tt.append(el("span", "tl", np ? np.title || label(t) : label(t)));
  if (np && np.artist) tt.append(el("span", "ar", np.artist));
  c.append(pic, tt, eq,
    iconBtn("arrow-counter-clockwise", "mini", "Back 10 seconds", () => api("media_seek", { tab: t.id, by: -10 })),
    iconBtn(t.playing ? "pause" : "play", "mini", "Play / pause", () => api("media_toggle", { tab: t.id })),
    iconBtn("arrow-clockwise", "mini", "Forward 10 seconds", () => api("media_seek", { tab: t.id, by: 10 })),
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
  if (failed) {
    // A failed download can be tried again, or dropped from the list.
    info.title = `${d.url || d.path}\nDownload ${d.state}. Retry to try again.`;
    row.append(dic, box,
      iconBtn("arrow-clockwise", "mini", "Retry", () => api("download_retry", { id: d.id })),
      iconBtn("x", "mini", "Remove from the list", () => api("download_remove", { id: d.id })));
    return row;
  }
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
  try {
    const u = new URL(url);
    if (u.origin === location.origin) { const p = PAGE_TABS[u.pathname.slice(1)]; return p ? "dsurf · " + p[1] : "dsurf"; }
    return u.protocol.startsWith("http") ? u.hostname.replace(/^www\./, "") : url;
  }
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
    if (o.img !== undefined) b.append(o.img ? Object.assign(el("img", "mimg"), { src: o.img, alt: "" }) : icon("puzzle-piece", "sm"));
    else if (o.tab) b.append(favicon(o.tab));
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
  if ((S.split || []).length > 1 && S.split.includes(tab.id)) items.push(["Swap split sides", () => api("swap_split"), "arrows-left-right"]);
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
  if (section !== "essential") items.push([section === "pinned" ? "Unpin tab" : "Pin tab", () => api("toggle_pin", { tab: tab.id }), section === "pinned" ? "push-pin-slash" : "push-pin", { kbd: "Ctrl+Shift+D" }]);
  if (tab.pinned_url && tab.pinned_url !== tab.url) items.push(["Reset to pinned page", () => api("reset_pinned", { tab: tab.id }), "arrow-counter-clockwise"]);
  items.push("-");
  items.push(["Bookmark tab", () => api("bookmark_toggle", { tab: tab.id }), "star", { kbd: tab.id === S.active ? "Ctrl+D" : "" }]);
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
  items.push("-");
  items.push(["Close tab", () => api("close_tab", { tab: tab.id }), "x", { kbd: "Ctrl+W" }]);
  items.push(["Close multiple tabs", null, "broom", { sub: [
    [`Close tabs below (${below.length})`, () => { for (const t of below) api("close_tab", { tab: t.id }); }, "arrow-down", { disabled: !below.length }],
    [`Close other tabs (${rest.length})`, () => { for (const t of rest) api("close_tab", { tab: t.id }); }, "x-circle", { disabled: !rest.length }],
    ["Close all unpinned tabs", () => api("close_unpinned"), "broom"],
    [`Close duplicate tabs${dups.length ? ` (${dups.length})` : ""}`, () => { for (const t of dups) api("close_tab", { tab: t.id }); }, "copy", { disabled: !dups.length }],
    "-",
    ["Reopen closed tab", () => api("reopen_closed_tab"), "arrow-counter-clockwise", { kbd: "Ctrl+Shift+T", disabled: !S.closed }],
  ] }]);
  // Less common actions, one level down (keeps the menu scannable).
  const more = [];
  more.push(["Duplicate tab", () => api("open_url", { url: tab.url, new_tab: true }), "copy"]);
  more.push(["Read later", () => api("read_later", { tab: tab.id }), "bookmark-simple"]);
  if (!S.private) more.push(["Move to new window", () => api("tab_new_window", { tab: tab.id }), "app-window"]);
  if (tab.id !== S.active && tab.lifecycle !== "discarded") more.push(["Unload tab", () => api("sleep_tab", { tab: tab.id }), "moon"]);
  if (/^https?:/.test(tab.url || "")) more.push(["Open in private window", () => api("new_private_window", { url: tab.url }), "eye-slash"]);
  if ((S.profiles || []).length && /^https?:/.test(tab.url || "") && !S.private) {
    more.push({ head: "Open in profile" }, ["Default", () => api("open_in_profile", { url: tab.url, profile: "" }), "user-circle"]);
    for (const p of S.profiles) more.push([p.name, () => api("open_in_profile", { url: tab.url, profile: p.id }), null, { glyph: p.icon }]);
    more.push("-");
  }
  if (tab.id === S.active) more.push(["Boost this site…", () => api("boost_site"), "magic-wand"]);
  more.push([S.route ? "Remove route for domain" : "Add route for domain", () => api(S.route ? "unroute_site" : "route_site"), "path"]);
  items.push("-");
  items.push(["More", null, "dots-three", { sub: more }]);
  showMenu(items, x, y);
}

// App menu (⋯ in the title bar).
function appMenu(anchor) {
  const r = anchor.getBoundingClientRect();
  const P = S && S.prefs || {};
  showMenu([
    ["New tab", () => api("new_tab"), "plus", { kbd: "Ctrl+T" }],
    ["New window", () => api("new_window"), "app-window", { kbd: "Ctrl+N" }],
    ["New private window", () => api("new_private_window"), "eye-slash", { kbd: "Ctrl+Shift+P" }],
    ["New space", () => ask("Space name", "Space", "new_workspace"), "squares-four"],
    "-",
    ["History", null, "clock-counter-clockwise", { sub: [
      ["Show history", () => api("show_history"), "clock-counter-clockwise", { kbd: "Ctrl+H" }],
      ["Library", () => api("open_library"), "books", { kbd: "Alt+Shift+L" }],
      ["Reopen closed tab", () => api("reopen_closed_tab"), "arrow-counter-clockwise", { kbd: "Ctrl+Shift+T", disabled: !(S && S.closed) }],
      "-",
      ["Clear browsing history…", () => api("open_settings", { pane: "privacy" }), "broom"],
    ] }],
    ["Bookmarks", null, "bookmarks-simple", { sub: [
      ["Bookmark this page", () => api("bookmark_toggle"), "star", { kbd: "Ctrl+D" }],
      ["Show bookmarks bar", () => api("toggle_bookmarks_bar"), "bookmark-simple", { check: P.bookmarks_bar !== false, kbd: "Ctrl+Shift+B" }],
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
    ["Save page as…", () => api("save_page"), "download-simple"],
    ["Save screenshot", () => api("screenshot"), "camera"],
    ["Share page…", () => api("share"), "export"],
    { zoom: true },
    "-",
    ["Agent Center", () => api("open_agents"), "robot"],
    ["Extensions", () => api("open_settings", { pane: "extensions" }), "puzzle-piece"],
    ["Settings", () => api("open_settings"), "gear-six", { kbd: "Ctrl+," }],
    ["More tools", null, "wrench", { sub: [
      ["Boost this site", () => api("boost_site"), "magic-wand", { kbd: "Ctrl+Alt+B" }],
      ["Mods", () => api("open_settings_mods"), "paint-brush"],
      ["Keyboard shortcuts", () => api("open_settings_shortcuts"), "keyboard"],
      ["Space theme…", () => openThemePicker(), "palette"],
      ["Developer tools", () => api("devtools"), "terminal-window", { kbd: "F12" }],
    ] }],
    ["Welcome tour", () => api("open_welcome"), "sparkle"],
    "-",
    ["Close window", () => api("window_close"), "x"],
  ], Math.max(6, r.right - 230), r.top > innerHeight / 2 ? r.top - 4 : r.bottom + 4);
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

const isShared = (f) => !!f.feed && f.feed.startsWith("file:") && f.feed.endsWith(".dsurf.json");
function folderMenu(f, x, y) {
  showMenu([
    ...(isShared(f) ? [["Add this page to the shared folder", () => api("shared_add_page", { folder: f.id }), "plus"],
      ["Refresh", () => api("refresh_feeds"), "arrows-clockwise"]] : []),
    ["Rename folder…", () => ask("Folder name", f.name, "rename_folder", { folder: f.id }), "pencil-simple"],
    ["Change icon…", () => openIconPicker({ kind: "folder", id: f.id, icon: f.icon || "" }), "smiley"],
    ["Delete folder (keeps tabs)", () => api("delete_folder", { folder: f.id }), "trash", { danger: true }],
  ], x, y);
}

function wsMenu(w, x, y) {
  showMenu([
    ["Rename…", () => ask("Space name", w.name, "rename_workspace", { workspace: w.id }), "pencil-simple"],
    ["Change icon…", () => openIconPicker({ kind: "space", id: w.id, icon: w.icon }), "smiley"],
    ["Theme…", () => { if (w.id !== S.current) api("switch_workspace", { workspace: w.id }); openThemePicker(w.id); }, "palette"],
    ...(w.id === S.current ? [{ head: "Sort tabs" },
      ["By name", () => api("sort_tabs", { by: "name" }), "list"],
      ["By site", () => api("sort_tabs", { by: "site" }), "globe-simple"],
      ["Most recently used first", () => api("sort_tabs", { by: "recent" }), "clock-counter-clockwise"],
      ["In the order opened", () => api("sort_tabs", { by: "opened" }), "list-checks"]] : []),
    "-",
    ...profileItems(w),
    "-",
    ["Close unpinned tabs", () => { api("switch_workspace", { workspace: w.id }); api("close_unpinned"); }, "broom"],
    ["Put space to sleep", () => { api("switch_workspace", { workspace: w.id }); api("unload_workspace"); }, "moon"],
    ["Delete space (closes its tabs)", () => api("delete_workspace", { workspace: w.id }), "trash", { danger: true }],
  ], x, y);
}

// ---------------------------------------------------------------- space icon picker

let iconFor = null; // { kind: "space" | "folder", id, icon }
let iconKind = "sym";
const EMOJI = [
  ["😀", "smile happy"], ["😎", "cool sunglasses"], ["🤓", "nerd study"], ["🥳", "party"], ["😴", "sleep"], ["🤖", "robot bot ai"],
  ["👻", "ghost"], ["👽", "alien"], ["💀", "skull"], ["🔥", "fire hot"], ["✨", "sparkles magic"], ["⭐", "star"],
  ["🌙", "moon night"], ["☀️", "sun day"], ["🌈", "rainbow"], ["⚡", "lightning fast"], ["❄️", "snow cold"], ["🌊", "wave sea"],
  ["🌱", "plant grow"], ["🌸", "flower blossom"], ["🍀", "clover luck"], ["🌲", "tree forest"], ["🍎", "apple fruit"], ["🍕", "pizza food"],
  ["☕", "coffee"], ["🍺", "beer"], ["🎂", "cake birthday"], ["🏠", "home house"], ["🏢", "office work building"], ["🏫", "school"],
  ["🏥", "hospital health"], ["🏦", "bank money"], ["🛒", "shopping cart"], ["✈️", "plane travel"], ["🚗", "car"], ["🚀", "rocket launch"],
  ["🚲", "bike"], ["⚽", "football soccer sport"], ["🏀", "basketball"], ["🎮", "game"], ["🎲", "dice"], ["🎯", "target goal"],
  ["🎨", "art paint design"], ["🎬", "film movie"], ["🎵", "music"], ["🎧", "headphones music"], ["📷", "camera photo"], ["📚", "books read"],
  ["📖", "book"], ["📝", "note write"], ["✏️", "pencil edit"], ["📌", "pin"], ["📎", "clip attach"], ["📅", "calendar date"],
  ["📊", "chart stats"], ["📈", "growth up"], ["💼", "briefcase work"], ["💰", "money"], ["💳", "card pay"], ["💡", "idea light"],
  ["🔧", "tool wrench"], ["🔨", "hammer build"], ["⚙️", "settings gear"], ["🧪", "test lab"], ["🔬", "science"], ["💻", "laptop code"],
  ["🖥️", "desktop computer"], ["📱", "phone mobile"], ["🔒", "lock secure"], ["🔑", "key"], ["🛡️", "shield"], ["🐛", "bug"],
  ["📦", "package box"], ["🗂️", "folder files"], ["📁", "folder"], ["📰", "news"], ["✉️", "mail email"], ["💬", "chat"],
  ["❤️", "heart love"], ["💙", "blue heart"], ["💚", "green heart"], ["💜", "purple heart"], ["🧡", "orange heart"], ["🖤", "black heart"],
  ["✅", "done check"], ["❗", "important"], ["❓", "question"], ["🏆", "trophy win"], ["🎁", "gift"], ["🐶", "dog"],
  ["🐱", "cat"], ["🦊", "fox"], ["🐼", "panda"], ["🦄", "unicorn"], ["🐝", "bee"], ["🐢", "turtle"],
];
function openIconPicker(target) {
  iconFor = target;
  closeThemePicker();
  iconKind = target.icon && !target.icon.startsWith("ph:") ? "emoji" : "sym";
  $("icon-filter").value = "";
  $("icon-text").value = target.icon.startsWith("ph:") ? "" : target.icon;
  $("icon-default").hidden = target.kind !== "folder";
  buildIconGrid();
  $("icon-panel").hidden = false;
  const cur = $("icon-grid").querySelector('[aria-pressed="true"]');
  if (cur) cur.scrollIntoView({ block: "nearest" });
  $("icon-filter").focus();
}
function buildIconGrid() {
  if (!iconFor) return;
  for (const b of $("icon-kind").children) b.setAttribute("aria-pressed", String(b.dataset.v === iconKind));
  const f = $("icon-filter").value.trim().toLowerCase();
  const items = iconKind === "sym"
    ? dsurfIcons.SPACE.filter((n) => !f || n.includes(f)).map((n) => ["ph:" + n, n.replace(/-/g, " "), () => icon(n)])
    : EMOJI.filter(([e, k]) => !f || k.includes(f)).map(([e, k]) => [e, k, () => el("span", "emoji", e)]);
  $("icon-grid").replaceChildren(...items.map(([v, title, make]) => {
    const b = el("button");
    b.append(make());
    b.title = title;
    b.setAttribute("aria-pressed", String(iconFor.icon === v));
    b.onclick = () => setPickedIcon(v);
    return b;
  }));
  if (!items.length) $("icon-grid").append(el("div", "muted", "No match"));
}
function setPickedIcon(v) {
  if (!iconFor) return;
  if (iconFor.kind === "folder") api("set_folder_icon", { folder: iconFor.id, text: v });
  else if (v) api("set_workspace_icon", { workspace: iconFor.id, text: v });
  else return;
  closeIconPicker();
}
function closeIconPicker() { $("icon-panel").hidden = true; iconFor = null; }
for (const b of $("icon-kind").children) b.onclick = () => { iconKind = b.dataset.v; buildIconGrid(); };
$("icon-filter").addEventListener("input", buildIconGrid);
$("icon-filter").addEventListener("keydown", (e) => {
  if (e.key === "Enter") { e.preventDefault(); $("icon-grid").querySelector("button")?.click(); }
  if (e.key === "Escape") closeIconPicker();
});
$("icon-close").onclick = closeIconPicker;
$("icon-default").onclick = () => setPickedIcon("");
$("icon-use").onclick = () => { const v = $("icon-text").value.trim(); if (v) setPickedIcon(v); };
$("icon-text").addEventListener("keydown", (e) => { if (e.key === "Enter") $("icon-use").click(); });

// ---------------------------------------------------------------- tab search (sidebar)

let tabFilter = "";
function openTabFilter() {
  $("tab-filter-row").hidden = false;
  $("tab-filter").focus();
  $("tab-filter").select();
}
function closeTabFilter() {
  $("tab-filter-row").hidden = true;
  $("tab-filter").value = "";
  if (tabFilter) { tabFilter = ""; render(); }
}
$("tab-filter-btn").onclick = () => ($("tab-filter-row").hidden ? openTabFilter() : closeTabFilter());
$("tab-filter-x").onclick = closeTabFilter;
$("tab-filter").addEventListener("input", () => { tabFilter = $("tab-filter").value; render(); });
$("tab-filter").addEventListener("keydown", (e) => {
  if (e.key === "Escape") { e.preventDefault(); closeTabFilter(); }
  if (e.key === "Enter") {
    e.preventDefault();
    const first = $("lists").querySelector(".tab[data-id]:not(.filtered)");
    if (first) { api("activate", { tab: Number(first.dataset.id) }); closeTabFilter(); }
  }
});
// Hide rows that do not match; folders without a match hide too.
function applyTabFilter(ws, q, hit) {
  const lists = $("lists");
  lists.classList.toggle("filtering", !!q);
  const byId = new Map([...ws.pinned, ...(ws.folders || []).flatMap((f) => f.tabs), ...ws.tabs].map((t) => [String(t.id), t]));
  let shown = 0;
  for (const r of lists.querySelectorAll(".tab[data-id]")) {
    const t = byId.get(r.dataset.id);
    const ok = !q || (t && hit(t));
    r.classList.toggle("filtered", !ok);
    if (ok) shown++;
  }
  for (const f of ws.folders || []) {
    const ok = !q || f.tabs.some(hit);
    const head = rowCache.get("f" + f.id)?.node;
    const box = rowCache.get("fb" + f.id)?.node;
    if (head) head.classList.toggle("filtered", !ok);
    if (box) box.classList.toggle("filtered", !ok);
  }
  let none = $("tab-filter-none");
  if (q && !shown) {
    if (!none) { none = el("div", "muted", "No matching tabs"); none.id = "tab-filter-none"; lists.append(none); }
  } else if (none) none.remove();
}

// ---------------------------------------------------------------- selection glide

// The selected tab's pill slides from the old row to the new one.
function pillStart() {
  const r = $("lists").querySelector(".tab.active");
  return r && animateEnter ? { id: r.dataset.id, rect: r.getBoundingClientRect() } : null;
}
function pillGlide(from) {
  const to = $("lists").querySelector(".tab.active");
  if (!from || !to || to.dataset.id === from.id || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
  const lists = $("lists");
  const lr = lists.getBoundingClientRect();
  const nr = to.getBoundingClientRect();
  if (!nr.height || !from.rect.height) return;
  const place = (r) => ({ top: `${r.top - lr.top + lists.scrollTop}px`, left: `${r.left - lr.left}px`, width: `${r.width}px`, height: `${r.height}px` });
  const g = el("div", "pill-ghost");
  g.style.borderRadius = getComputedStyle(to).borderRadius;
  Object.assign(g.style, place(nr));
  lists.prepend(g);
  to.classList.add("pill-in");
  const done = () => { g.remove(); to.classList.remove("pill-in"); };
  g.animate([place(from.rect), place(nr)], { duration: 240, easing: "cubic-bezier(.2,.8,.2,1)" }).onfinish = done;
  setTimeout(done, 600);
}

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
$("profile-btn").onclick = (e) => {
  const w = S && (S.workspaces.find((x) => x.id === S.current) || S.workspaces[0]);
  if (!w) return;
  const r = e.currentTarget.getBoundingClientRect();
  showMenu(profileItems(w), r.left, r.top - 4);
};
// The site panel floats over the tab list, anchored under the address.
// A site's icon from its host name (globe if it has none).
function siteIcon(host) {
  const img = document.createElement("img");
  img.alt = "";
  img.src = `https://${String(host || "").replace(/^https?:\/\//, "").split("/")[0]}/favicon.ico`;
  img.onerror = () => img.replaceWith(icon("globe-simple", "sm"));
  return img;
}
function openSitePanel() {
  const p = $("shields-panel");
  if (!p.hidden) { p.hidden = true; return; }
  const a = $("address-row");
  p.style.top = (a.offsetTop + a.offsetHeight + 6) + "px";
  p.hidden = false;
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
$("agents-btn").onclick = () => api("open_agents");
// Browse | Work: Work opens the canvas; Browse goes back to the last page.
$("mode-work").onclick = () => api("open_work");
$("mode-browse").onclick = () => {
  if (!S) return;
  if (S.dock === "work.html") { api("dock_close"); return; }
  if (S.active_page !== "work.html") return;
  const ws = S.workspaces.find((w) => w.id === S.current) || S.workspaces[0];
  const all = [...S.essentials, ...ws.pinned, ...(ws.folders || []).flatMap((f) => f.tabs), ...ws.tabs];
  const i = all.findIndex((t) => t.id === S.active);
  const other = all[i - 1] || all[i + 1] || all.find((t) => t.id !== S.active);
  if (other) api("activate", { tab: other.id }); else api("new_tab");
};
// The space header is the space switcher (one space shows at a time).
$("ws-switch").onclick = (e) => {
  if (!S) return;
  const r = e.currentTarget.getBoundingClientRect();
  const cur = S.workspaces.find((w) => w.id === S.current) || S.workspaces[0];
  showMenu([
    ...S.workspaces.map((w, i) => [w.name, () => api("switch_workspace", { workspace: w.id }), null,
      { glyph: w.icon, check: w.id === S.current, kbd: i < 9 ? `Ctrl+${i + 1}` : undefined }]),
    "-",
    ["New space…", () => ask("Space name", "Space", "new_workspace"), "plus"],
    ["Edit this space…", () => setTimeout(() => wsMenu(cur, r.left, r.bottom + 4), 0), "pencil-simple"],
  ], r.left, r.bottom + 4);
};
$("ws-switch").oncontextmenu = (e) => {
  e.preventDefault();
  const cur = S && (S.workspaces.find((w) => w.id === S.current) || S.workspaces[0]);
  if (cur) wsMenu(cur, e.clientX, e.clientY);
};
$("ws-new").onclick = () => api("new_tab");
$("tasks-btn").onclick = () => api("open_tasks");
$("notes-btn").onclick = () => api("open_notes");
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
$("little-expand").onclick = () => api("little_expand");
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
$("shields").onclick = () => openSitePanel();
// Extensions: each one with a popup opens it; the rest say what they do.
$("ext-btn").onclick = (e) => {
  if (!S) return;
  const r = e.currentTarget.getBoundingClientRect();
  const list = S.extensions || [];
  showMenu([
    { head: "Extensions" },
    ...list.map((x) => [x.name, () => api("ext_popup", { id: x.id }), null,
      { img: x.icon || "", disabled: !x.enabled, kbd: !x.enabled ? "Off" : x.popup ? "" : "No popup" }]),
    "-",
    ["Manage extensions", () => api("open_settings", { pane: "extensions" }), "gear-six"],
  ], r.left, r.bottom + 4);
};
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

// Hover a tab for a moment: a card with its last snapshot, title and site.
const tabPreview = (() => {
  let timer = 0, row = null, card = null;
  const hide = () => {
    clearTimeout(timer); timer = 0;
    if (row && row.dataset.tip && !row.title) row.title = row.dataset.tip;
    row = null;
    if (card) card.classList.remove("on");
  };
  document.addEventListener("mouseover", (e) => {
    const r = e.target.closest && e.target.closest(".tab[data-id]");
    if (r === row) return;
    hide();
    if (!r || r.classList.contains("active") || document.body.classList.contains("resizing")) return;
    row = r;
    timer = setTimeout(() => api("tab_preview", { tab: Number(r.dataset.id) }), 600);
  });
  document.addEventListener("mouseleave", hide);
  document.addEventListener("pointerdown", hide, true);
  return {
    show(id, src) {
      if (!row || Number(row.dataset.id) !== id) return;
      // The row's tooltip holds "title\nurl"; the card replaces it.
      const tip = (row.dataset.tip = row.title || row.dataset.tip || "").split("\n");
      row.removeAttribute("title");
      const t = { title: tip[0], url: tip[1] || "" };
      if (!card) {
        card = el("div", "tab-preview");
        card.append(el("img"), el("div", "pt"), el("div", "pd"));
        document.body.append(card);
      }
      card.querySelector("img").src = src;
      card.querySelector(".pt").textContent = (t && t.title) || "";
      card.querySelector(".pd").textContent = t ? domainOf(t.url) : "";
      const rect = row.getBoundingClientRect();
      const h = 170;
      const top = Math.max(8, Math.min(innerHeight - h - 8, rect.bottom + 4));
      card.style.top = top + "px";
      card.classList.add("on");
    },
    hide,
  };
})();

// ------------------------------------------------------------ drops from outside

// Things dragged onto the sidebar from a page or from Explorer: files open
// as tabs, a link opens as a tab (offered as a bookmark), an image is saved.
function droppedUrl(dt) {
  const list = (dt.getData("text/uri-list") || "").split(/\r?\n/).find((l) => l && !l.startsWith("#"));
  const u = (list || dt.getData("text/plain") || "").trim();
  return /^https?:\/\/\S+$/i.test(u) ? u : "";
}
function droppedTitle(dt) {
  const html = dt.getData("text/html") || "";
  const m = /<a[^>]*>([\s\S]*?)<\/a>/i.exec(html);
  return m ? m[1].replace(/<[^>]+>/g, "").trim().slice(0, 200) : "";
}
function droppedImage(dt, url) {
  const html = dt.getData("text/html") || "";
  const img = /<img[^>]+src="([^"]+)"/i.exec(html);
  if (img && /^https?:/i.test(img[1]) && !/<a[\s>]/i.test(html)) return img[1];
  return /\.(png|jpe?g|gif|webp|avif|svg|bmp)(\?|#|$)/i.test(url) ? url : "";
}
const outside = (dt) => !dt.types.includes("text/dsurf-tab") &&
  (dt.types.includes("Files") || dt.types.includes("text/uri-list"));
document.addEventListener("dragover", (e) => {
  if (!outside(e.dataTransfer)) return;
  e.preventDefault();
  e.dataTransfer.dropEffect = "copy";
  document.body.classList.add("drop-in");
});
document.addEventListener("dragleave", (e) => { if (!e.relatedTarget) document.body.classList.remove("drop-in"); });
document.addEventListener("drop", (e) => {
  document.body.classList.remove("drop-in");
  const dt = e.dataTransfer;
  if (!outside(dt)) return;
  e.preventDefault();
  const url = droppedUrl(dt);
  if (url) {
    const img = droppedImage(dt, url);
    if (img) api("drop_image", { url: img });
    else api("drop_link", { url, title: droppedTitle(dt) });
    return;
  }
  if (dt.files && dt.files.length && window.chrome && chrome.webview && chrome.webview.postMessageWithAdditionalObjects) {
    chrome.webview.postMessageWithAdditionalObjects("dsurf-files", dt.files);
  }
});

// ------------------------------------------------------------ calendar card

// Today's next meetings above the quick buttons (subscribed ICS calendars).
let CALS = [];
function renderCalCard() {
  const box = $("cal-card");
  if (!CALS.length || !window.dsurfCal) { box.hidden = true; return; }
  const now = Date.now();
  const d0 = new Date(); d0.setHours(0, 0, 0, 0);
  const d1 = new Date(d0); d1.setDate(d1.getDate() + 1);
  const d2 = new Date(d1); d2.setDate(d2.getDate() + 1);
  const today = dsurfCal.between(CALS, d0.getTime(), d1.getTime());
  const allDay = today.filter((o) => o.allDay);
  const left = today.filter((o) => !o.allDay && o.end > now);
  const head = el("button", "cal-head");
  head.title = "Open the calendar";
  head.append(icon("calendar-blank", "sm"), el("span", "", "Today"), el("span", "muted", d0.toLocaleDateString(undefined, { weekday: "short", month: "short", day: "numeric" })));
  head.onclick = () => api("open_calendar");
  const err = CALS.find((c) => c.error);
  if (err) { const w = el("span", "cal-warn", "!"); w.title = `${err.name}: ${err.error}`; head.append(w); }
  const rows = [];
  const row = (o, label) => {
    const r = el("div", "cal-ev" + (o.start <= now && now < o.end ? " now" : ""));
    const bar = el("span", "cal-bar"); bar.style.background = o.cal.color;
    const txt = el("div", "cal-txt");
    const t = el("b", "", o.title); t.title = o.title + (o.location ? ` · ${o.location}` : "");
    const soon = dsurfCal.soon(o, now);
    txt.append(t, el("small", "", (label ? label + " " : "") + dsurfCal.span(o) + (soon ? ` · ${soon}` : "")));
    r.append(bar, txt);
    if (o.link && o.start - now < 15 * 60e3 && o.end > now) {
      const j = el("button", "cal-join", "Join");
      j.title = o.link;
      j.onclick = (e) => { e.stopPropagation(); api("open_url", { url: o.link, new_tab: true }); };
      r.append(j);
    }
    r.onclick = () => api("open_calendar");
    return r;
  };
  if (allDay.length) {
    const c = el("div", "cal-allday", allDay.map((o) => o.title).join(" · "));
    c.title = c.textContent;
    rows.push(c);
  }
  for (const o of left.slice(0, 3)) rows.push(row(o));
  if (left.length > 3) rows.push(el("div", "cal-more", `+${left.length - 3} more today`));
  if (!left.length) {
    const next = dsurfCal.between(CALS, d1.getTime(), d2.getTime()).find((o) => !o.allDay);
    rows.push(el("div", "cal-more", "No more meetings today"));
    if (next) rows.push(row(next, "Tomorrow"));
  }
  box.replaceChildren(head, ...rows);
  box.hidden = false;
}
setInterval(renderCalCard, 30e3);

window.dsurf = {
  calendar(data) { CALS = data.calendars || []; renderCalCard(); },
  preview(id, src) { tabPreview.show(id, src); },
  update(state) {
    S = state;
    const t0 = performance.now();
    render();
    // Profiling (DSURF_PROF): how long the sidebar takes to redraw.
    if (S.prof) requestAnimationFrame(() => api("prof", { what: "js:render", ms: performance.now() - t0 }));
  },
  toast(msg, action) {
    const t = $("toast");
    t.replaceChildren(icon(action ? "info" : /remov|forgot|clear|cancel/i.test(msg) ? "info" : "check-circle", "sm"), el("span", "", msg));
    // One or two buttons; `args` go with the command.
    for (const a of [action, action && action.alt]) {
      if (!a || !a.cmd) continue;
      const b = el("button", "toast-act" + (a === action ? "" : " alt"), a.label || "Open");
      b.onclick = () => { api(a.cmd, a.args || {}); t.hidden = true; clearTimeout(toastTimer); };
      t.append(b);
    }
    t.classList.remove("out");
    t.hidden = false;
    t.style.animation = "none";
    void t.offsetWidth;
    t.style.animation = "";
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      t.classList.add("out");
      toastTimer = setTimeout(() => { t.hidden = true; t.classList.remove("out"); }, 200);
    }, action ? action.stay || 9000 : 2600);
  },
  find() {
    $("find-bar").hidden = false;
    const go = () => { $("find").focus(); $("find").select(); };
    go();
    // Again once the view has keyboard focus (Ctrl+F came from the page).
    setTimeout(go, 90);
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
api("calendar_get");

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
