// dsurf floating command bar: address field, tab switcher and command
// palette in one (opened with Ctrl+L / Ctrl+T / Ctrl+K or by clicking the
// sidebar address).
"use strict";
if (new URLSearchParams(location.search).get("pop")) document.documentElement.setAttribute("data-pop", "1");

const W = new URLSearchParams(location.search).get("w");
const $ = (id) => document.getElementById(id);
let S = null;
let mode = "url"; // url | new | command | ask
let ask = null; // {label, cmd, args} in ask mode
let items = [];
let historyHits = []; // [{url, title, visits, last}] for the current query
let bookmarkHits = []; // [{id, title, url, path}]
let bmFolder = null; // {title, items: [{id, title, url, folder}]} in "bookmarks" mode
let historyFor = null;
let historyTimer = null;
let sel = 0;

function api(cmd, args = {}) {
  fetch(`/api?w=${W}&c=${encodeURIComponent(JSON.stringify({ cmd, ...args }))}`).catch(() => {});
}

function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

const ic = (n, c) => dsurfIcons.ic(n, c);
// Icon per command (default: "command").
const CMD_ICON = {
  new_tab: "plus", reopen_closed_tab: "arrow-counter-clockwise", close_tab: "x", copy_url: "link-simple", copy_url_markdown: "copy",
  share_email: "envelope-simple", split_layout_vertical: "columns", split_layout_horizontal: "rows", split_layout_grid: "squares-four",
  unsplit: "square", toggle_compact: "sidebar-simple", toggle_sidebar_side: "arrows-left-right", toggle_pin: "push-pin",
  reset_pinned: "arrow-counter-clockwise", toggle_essential: "star", rename_tab: "pencil-simple", new_folder: "folder-simple",
  new_live_folder: "rss", refresh_feeds: "arrows-clockwise", shared_folder_new: "share-network", shared_folder_join: "share-network", new_workspace: "plus", next_workspace: "caret-right",
  prev_workspace: "caret-left", theme_picker: "palette", cycle_workspace_theme: "drop", open_settings: "gear-six", open_agents: "robot", open_tasks: "check-square", open_notes: "notepad", open_calendar: "calendar-blank", paste_files: "copy-simple", pip: "frame-corners", cast_screen: "monitor", swap_split: "arrows-left-right", shortcut_sheet: "keyboard", toggle_narrow: "sidebar-simple", screenshot_full: "camera", save_pdf: "printer", read_later: "bookmark-simple", reading_list: "book-open", device_preview: "monitor", sort_tabs_name: "list", sort_tabs_site: "globe-simple", sort_tabs_recent: "clock-counter-clockwise",
  open_library: "books", boost_site: "magic-wand", share: "export", profile_new: "user-circle", open_settings_shortcuts: "keyboard",
  open_settings_mods: "paint-brush", open_settings_extensions: "puzzle-piece", route_site: "arrow-square-out", unroute_site: "x-circle", close_unpinned: "broom", tidy_up: "broom", little_window: "app-window", little_expand: "corners-out", close_duplicates: "copy-simple",
  unload_workspace: "moon", unload_other_workspaces: "moon", zap: "cursor-click", show_history: "clock-counter-clockwise",
  history_clear: "trash", vault_ask: "key", vault_forget: "key", find: "magnifying-glass", zoom_in: "plus", zoom_out: "minus",
  zoom_reset: "magnifying-glass", hard_reload: "arrow-clockwise", devtools: "terminal-window", new_window: "app-window",
  toggle_agent: "sparkle", open_start: "house", translate_page: "text-aa", open_work: "tree-structure", bookmark_toggle: "star", import_browser: "tray-arrow-down",
};

// Shown when the bar opens empty (Arc/Raycast-style starting points).
const QUICK = [
  ["Ask the agent about this page", "toggle_agent", "sparkle", "Ctrl+Shift+E"],
  ["Agent Center", "open_agents", "robot", ""],
  ["Tasks", "open_tasks", "check-square", ""],
  ["Notes", "open_notes", "notepad", "Ctrl+Alt+N"],
  ["Calendar", "open_calendar", "calendar-blank", ""],
  ["Library: history, bookmarks, downloads", "open_library", "books", "Alt+Shift+L"],
];

const COMMANDS = [
  ["Work: describe an outcome, helpers do it on a canvas", "open_work", "Ctrl+Shift+J"],
  ["Bookmark this page", "bookmark_toggle", "Ctrl+D"],
  ["Import bookmarks and history from another browser…", "import_browser", ""],
  ["New tab", "new_tab", "Ctrl+T"],
  ["Reopen closed tab", "reopen_closed_tab", "Ctrl+Shift+T"],
  ["Close tab", "close_tab", "Ctrl+W"],
  ["Copy current URL", "copy_url", "Ctrl+Shift+C"],
    ["Copy current URL as Markdown", "copy_url_markdown", ""],
  ["Share page by email", "share_email", ""],
  ["Split view: side by side", "split_layout_vertical", "Ctrl+Alt+V"],
    ["Split view: stacked", "split_layout_horizontal", "Ctrl+Alt+H"],
  ["Split view: grid (2×2)", "split_layout_grid", "Ctrl+Alt+G"],
  ["Unsplit", "unsplit", "Ctrl+Alt+U"],
  ["Toggle compact mode", "toggle_compact", "Ctrl+S"],
  ["Show the sidebar (compact mode)", "toggle_peek", "Ctrl+Alt+S"],
  ["Toggle sidebar side (left/right)", "toggle_sidebar_side", ""],
  ["Pin / unpin tab", "toggle_pin", "Ctrl+Shift+D"],
  ["Reset pinned tab to its pinned page", "reset_pinned", ""],
  ["Add tab to Essentials", "toggle_essential", ""],
  ["Rename tab", "rename_tab", "F2"],
    ["New folder", "new_folder", ""],
  ["New live folder (RSS/Atom feed)", "new_live_folder", ""],
  ["New shared folder (OneDrive, Google Drive, Dropbox)", "shared_folder_new", ""],
  ["Add a shared folder someone shared with you", "shared_folder_join", ""],
  ["Refresh live folders", "refresh_feeds", ""],
  ["New workspace", "new_workspace", ""],
  ["Next workspace", "next_workspace", "Ctrl+Alt+→"],
  ["Previous workspace", "prev_workspace", "Ctrl+Alt+←"],
  ["Edit space theme (colours, gradient, texture)…", "theme_picker", ""],
  ["Cycle space colour", "cycle_workspace_theme", ""],
  ["Settings", "open_settings", "Ctrl+,"],
  ["What's new in this version of dsurf", "whats_new", ""],
  ["Library (history, downloads, boosts)", "open_library", "Alt+Shift+L"],
  ["Downloads", "open_downloads", "Ctrl+J"],
  ["Agent Center (running, finished and scheduled agents)", "open_agents", ""],
  ["Tasks (lists, week view)", "open_tasks", ""],
  ["Notes (folders, tags, history)", "open_notes", ""],
  ["Paste copied files into the page (from File Explorer)", "paste_files", ""],
  ["Picture in picture (video)", "pip", "Ctrl+Shift+]"],
  ["Cast the screen to a TV or wireless display", "cast_screen", ""],
  ["All keyboard shortcuts", "shortcut_sheet", "Ctrl+/"],
  ["Icons-only sidebar (on / off)", "toggle_narrow", ""],
  ["Screenshot of the whole page", "screenshot_full", ""],
  ["Save the page as PDF", "save_pdf", ""],
  ["Read later (add to the reading list)", "read_later", ""],
  ["Reading list", "reading_list", ""],
  ["Swap split sides", "swap_split", ""],
  ["Preview the page at phone, tablet or laptop size (developers)", "device_preview", "Ctrl+Shift+M"],
  ["Sort tabs by name", "sort_tabs_name", ""],
  ["Sort tabs by site", "sort_tabs_site", ""],
  ["Sort tabs: most recently used first", "sort_tabs_recent", ""],
  ["Boost this site (colours, font, dark mode)", "boost_site", "Ctrl+Alt+B"],
  ["Share page…", "share", ""],
  ["New profile (separate logins for a space)", "profile_new", ""],
  ["Keyboard shortcuts", "open_settings_shortcuts", ""],
  ["Manage mods", "open_settings_mods", ""],
  ["Extensions (Chrome Web Store add-ons)", "open_settings_extensions", ""],
  ["Always open this site in this workspace", "route_site", ""],
  ["Stop routing this site", "unroute_site", ""],
  ["Close unpinned tabs in this workspace", "close_unpinned", "Ctrl+Shift+K"],
  ["Tidy up: close tabs untouched for 30 minutes", "tidy_up", "Ctrl+Alt+K"],
  ["Close duplicate tabs", "close_duplicates", ""],
  ["Unload (sleep) this workspace", "unload_workspace", ""],
  ["Unload all other workspaces", "unload_other_workspaces", ""],
  ["Zap an element (hide it on this site)", "zap", ""],
    ["Show history", "show_history", "Ctrl+H"],
  ["Clear browsing history", "history_clear", ""],
    ["Save a login for this site (agent fills it blind)", "vault_ask", ""],
  ["Forget the saved login for this site", "vault_forget", ""],
  ["Find in page", "find", "Ctrl+F"],
  ["Zoom in", "zoom_in", "Ctrl+="],
  ["Zoom out", "zoom_out", "Ctrl+-"],
  ["Reset zoom", "zoom_reset", "Ctrl+0"],
  ["Hard reload", "hard_reload", "Ctrl+Shift+R"],
  ["Developer tools", "devtools", "F12"],
  ["New window", "new_window", "Ctrl+N"],
  ["Start page (clock, top sites, today's tasks)", "open_start", ""],
  ["Translate page", "translate_page", ""],
  ["New little window (one page, no sidebar)", "little_window", "Alt+L"],
  ["Little window: move page to main window / pop out", "little_expand", ""],
  ["Ask the agent", "toggle_agent", "Ctrl+Shift+E"],
];

function allTabs() {
  if (!S) return [];
  const out = S.essentials.map((t) => [t, null]);
  for (const w of S.workspaces) for (const t of [...w.pinned, ...w.tabs]) out.push([t, w]);
  return out;
}


// Fuzzy score: every query letter in order; word starts and runs of
// consecutive letters count more. 0 = no match. Also returns the matched
// positions for highlighting.
function score(hay, needle) {
  if (!needle) return { s: 1, at: [] };
  const h = hay.toLowerCase(), n = needle.toLowerCase();
  const at = [];
  let s = 0, i = 0, run = 0;
  for (const c of n) {
    if (c === " ") { run = 0; continue; }
    const j = h.indexOf(c, i);
    if (j === -1) return { s: 0, at: [] };
    const start = j === 0 || /[\s\-_./:]/.test(h[j - 1]);
    run = j === i && at.length ? run + 1 : 0;
    s += 1 + (start ? 6 : 0) + run * 3 - Math.min(j - i, 6) * 0.2;
    at.push(j);
    i = j + 1;
  }
  if (h.startsWith(n)) s += 10;
  return { s, at };
}

// Settings pages to jump to, with words people search for.
const SETTINGS = [
  ["look", "palette", "Look and Feel", "theme colors dark light font compact sidebar right"],
  ["tabs", "browser", "Tab Management", "sleep unload pinned close tabs archive naps freeze battery"],
  ["spaces", "squares-four", "Spaces", "workspaces routing"],
  ["profiles", "users", "Profiles", "cookies accounts"],
  ["glance", "eye", "Glance", "preview link"],
  ["search", "magnifying-glass", "Search", "engine google duckduckgo suggestions"],
  ["startup", "power", "Startup & Downloads", "restore session download folder"],
  ["privacy", "shield-check", "Privacy & Shields", "ads trackers cookies block https"],
  ["sync", "arrows-clockwise", "Sync", "folder onedrive dropbox drive git github computers devices"],
  ["passwords", "key", "Passwords", "logins saved fill autofill import csv"],
  ["import", "tray-arrow-down", "Import Data", "chrome firefox zen edge bookmarks history"],
  ["mods", "puzzle-piece", "Mods", "css custom"],
  ["shortcuts", "keyboard", "Keyboard Shortcuts", "keys hotkeys"],
  ["agent", "sparkle", "AI Agent", "claude dcode api key model logins profile"],
  ["about", "info", "About dsurf", "version update default browser"],
];

// Calculator: + - * / % ^, parentheses, pi/e, sqrt/sin/cos/tan/log/ln/abs/
// round/floor/ceil/min/max/pow. No eval; null when q is not a sum.
const CALC_FN = {
  sqrt: Math.sqrt, cbrt: Math.cbrt, abs: Math.abs, sin: Math.sin, cos: Math.cos, tan: Math.tan,
  asin: Math.asin, acos: Math.acos, atan: Math.atan, ln: Math.log, log: Math.log10, log2: Math.log2,
  exp: Math.exp, floor: Math.floor, ceil: Math.ceil, round: Math.round, min: Math.min, max: Math.max, pow: Math.pow,
};
function calc(q) {
  const src = q.replace(/^=\s*/, "").replace(/×/g, "*").replace(/÷/g, "/").replace(/,(?=\d{3}\b)/g, "");
  if (!/[\d)]\s*[-+*/%^]|^\s*[a-z]+\(|^\s*-?\s*\(/.test(src) && !/^(pi|e)$/i.test(src.trim())) return null;
  const toks = src.match(/\d*\.?\d+(?:e[-+]?\d+)?|[a-zπ]+|\*\*|[-+*/%^(),]|\S/gi) || [];
  let i = 0;
  const peek = () => toks[i];
  const next = () => toks[i++];
  function primary() {
    const t = next();
    if (t === undefined) throw 0;
    if (/^\d|^\./.test(t)) return parseFloat(t);
    if (t === "(") { const v = expr(); if (next() !== ")") throw 0; return v; }
    if (t === "-") return -power();
    if (t === "+") return power();
    const id = t.toLowerCase();
    if (id === "pi" || id === "π") return Math.PI;
    if (id === "e") return Math.E;
    if (CALC_FN[id] && peek() === "(") {
      next();
      const args = [expr()];
      while (peek() === ",") { next(); args.push(expr()); }
      if (next() !== ")") throw 0;
      return CALC_FN[id](...args);
    }
    throw 0;
  }
  function power() {
    const b = primary();
    if (peek() === "^" || peek() === "**") { next(); return Math.pow(b, unary()); }
    return b;
  }
  function unary() { if (peek() === "-") { next(); return -unary(); } return power(); }
  function term() {
    let v = unary();
    while (["*", "/", "%"].includes(peek())) {
      const op = next(); const r = unary();
      v = op === "*" ? v * r : op === "/" ? v / r : v % r;
    }
    return v;
  }
  function expr() {
    let v = term();
    while (peek() === "+" || peek() === "-") { const op = next(); const r = term(); v = op === "+" ? v + r : v - r; }
    return v;
  }
  try {
    const v = expr();
    if (i !== toks.length || !Number.isFinite(v)) return null;
    return String(Number.isInteger(v) ? v : +v.toPrecision(12));
  } catch (_) { return null; }
}

function looksLikeUrl(q) {
  return /^[a-z]+:\/\//i.test(q) || (/^[^\s]+\.[a-z]{2,}(\/.*)?$/i.test(q) && !/\s/.test(q)) || /^localhost(:\d+)?/.test(q);
}

function favicon(t) {
  const span = el("span", "icon letter");
  try {
    const u = new URL(t.url);
    if (u.protocol === "https:") {
      const img = el("img");
      img.src = t.favicon && /^https:/.test(t.favicon) ? t.favicon : `${u.origin}/favicon.ico`;
      img.alt = "";
      img.onerror = () => { img.remove(); span.classList.add("letter"); span.textContent = u.hostname.replace(/^www\./, "")[0].toUpperCase(); };
      span.classList.remove("letter");
      span.append(img);
      return span;
    }
  } catch {}
  span.textContent = "•";
  return span;
}

let webHits = [], webFor = "";
let keyList = [];
function requestHistory(q) {
  clearTimeout(historyTimer);
  // Settings › Search: no history suggestions while typing (Ctrl+H still works).
  if (mode !== "history" && S && S.prefs && S.prefs.search_suggestions === false) return;
  historyTimer = setTimeout(() => api("history_search", { text: q }), 80);
}

function build() {
  if (mode === "bookmarks") {
    const q = $("q").value.trim().toLowerCase();
    const list = bmFolder ? bmFolder.items : [];
    items = list
      .filter((b) => !q || (b.title || "").toLowerCase().includes(q) || (b.url || "").toLowerCase().includes(q))
      .slice(0, 200)
      .map((b) => b.folder
        ? { group: bmFolder.title, text: b.title, icon: "folder-simple", run: () => api("bookmark_folder", { id: b.id }) }
        : { group: bmFolder.title, text: b.title || b.url, sub: b.url.replace(/^https?:\/\/(www\.)?/, ""), fav: { url: b.url, favicon: "" }, run: (alt) => go(b.url, alt) });
    sel = Math.min(sel, Math.max(0, items.length - 1));
    render();
    return;
  }
  if (mode === "keys") {
    const q = $("q").value.trim().toLowerCase();
    items = keyList
      .filter((k) => !q || `${k.label} ${k.combo}`.toLowerCase().includes(q))
      .map((k) => ({ group: "Keyboard shortcuts", text: k.label, kbd: k.combo, icon: "keyboard", run: () => runCommand(k.command) }));
    sel = Math.min(sel, Math.max(0, items.length - 1));
    render();
    return;
  }
  if (mode === "history") {
    items = historyHits.map((h) => ({ group: "History", text: h.title || h.url, sub: h.url.replace(/^https?:\/\/(www\.)?/, ""),
      fav: { url: h.url, favicon: "" }, run: (alt) => go(h.url, alt) }));
    sel = Math.min(sel, Math.max(0, items.length - 1));
    render();
    return;
  }
  if (mode === "ask") {
        items = [{ group: ask.label, text: ask.secret ? "Enter to save (hidden)" : `Enter to confirm: ${$("q").value || "(empty)"}`, icon: "check",
            run: () => { const v = $("q").value; $("q").value = ""; api(ask.cmd, { ...ask.args, text: v }); if (ask.cmd !== "vault_ask_password") close(); } }];
    sel = 0;
    render();
    return;
  }
  const raw = $("q").value;
  const commandMode = mode === "command" || raw.startsWith(">");
  const q = (commandMode && raw.startsWith(">") ? raw.slice(1) : raw).trim();
  const out = [];
  const sum = !commandMode && q ? calc(q) : null;
  if (sum !== null) {
    out.push({ group: "Calculator", text: `= ${sum}`, sub: "Enter copies the result", icon: "equals",
      run: () => { api("copy_text", { text: sum }); close(false); } });
  }
  if (!commandMode && q) {
    if (looksLikeUrl(q)) out.push({ group: "Go", text: q, icon: "globe-simple", run: (alt) => go(q, alt) });
    out.push({ group: "Go", text: `Search for "${q}"`, icon: "magnifying-glass", run: (alt) => go(q, alt) });
    if (webFor === q) {
      for (const s of webHits.slice(0, 5)) out.push({ group: "Suggestions", text: s, icon: "magnifying-glass", run: (alt) => go(s, alt) });
    }
    if (!looksLikeUrl(q) && q.length > 2) {
      out.push({ group: "Go", text: `Ask the agent: ${q}`, icon: "sparkle", sub: "about this page", kbd: "Ctrl+Enter",
        run: () => { api("agent_ask", { text: q }); close(false); } });
    }
  }
  if (!q && mode !== "new") {
    for (const [name, cmd, iconName, kbd] of QUICK) {
      out.push({ group: "Quick actions", text: name, icon: iconName, kbd, quick: true, run: () => runCommand(cmd) });
    }
  }
  if (!commandMode && q && historyFor === q) {
    for (const b of bookmarkHits) {
      out.push({ group: "Bookmarks", text: b.title || b.url, sub: b.path || b.url.replace(/^https?:\/\/(www\.)?/, ""), fav: { url: b.url, favicon: "" },
        run: (alt) => go(b.url, alt) });
    }
    const marked = new Set(bookmarkHits.map((b) => b.url));
    for (const h of historyHits.filter((x) => !marked.has(x.url))) {
      out.push({ group: "History", text: h.title || h.url, sub: h.url.replace(/^https?:\/\/(www\.)?/, ""), fav: { url: h.url, favicon: "" },
        run: (alt) => go(h.url, alt) });
    }
  }
  if (!commandMode) {
    const tabs = [];
    for (const [t, w] of allTabs()) {
      if (!q && t.id === S.active) continue;
      const m = score(t.title || "", q);
      const inUrl = q && (t.url || "").toLowerCase().includes(q.toLowerCase());
      if (m.s || inUrl) {
        tabs.push({ group: "Switch to tab", text: t.title || t.url, at: m.at, sub: w ? w.name : "Essential", fav: t,
          rank: m.s + (inUrl ? 4 : 0), run: () => api("activate", { tab: t.id }) });
      }
    }
    if (q) tabs.sort((a, b) => b.rank - a.rank);
    out.push(...tabs.slice(0, 12));
  }
  const cmds = [];
  for (const [name, cmd, kbd] of COMMANDS) {
    if (!q) {
      if ((commandMode || mode === "new") && !QUICK.some((x) => x[1] === cmd)) cmds.push({ group: "Commands", text: name, kbd, at: [], icon: CMD_ICON[cmd] || "command", rank: 0, run: () => runCommand(cmd) });
      continue;
    }
    const m = score(name, q);
    if (m.s) cmds.push({ group: "Commands", text: name, kbd, at: m.at, icon: CMD_ICON[cmd] || "command", rank: m.s, run: () => runCommand(cmd) });
  }
  if (q) cmds.sort((a, b) => b.rank - a.rank);
  out.push(...cmds);
  if (q && q.length > 1) {
    const sets = [];
    for (const [pane, icon, name, words] of SETTINGS) {
      const m = score(name, q);
      const w = words.includes(q.toLowerCase());
      if (m.s || w) sets.push({ group: "Settings", text: name, at: m.at, sub: w && !m.s ? q : "", icon, rank: m.s + (w ? 5 : 0),
        run: () => { close(false); api("open_settings", { pane }); } });
    }
    sets.sort((a, b) => b.rank - a.rank);
    out.push(...sets.slice(0, 4));
  }
  items = out.slice(0, 40);
  sel = Math.min(sel, Math.max(0, items.length - 1));
  render();
}

function render() {
  const list = $("list");
  list.replaceChildren();
  let group = null;
  items.forEach((it, i) => {
    if (it.group !== group) { group = it.group; list.append(el("div", "group", group)); }
    const d = el("div", "item" + (i === sel ? " sel" : ""));
    d.setAttribute("role", "option");
    if (it.fav) d.append(favicon(it.fav));
    else { const s = el("span", "icon"); if (it.icon) s.append(ic(it.icon)); d.append(s); }
    const text = el("span", "text");
    // Matched letters in bold.
    if (it.at && it.at.length) {
      const set = new Set(it.at);
      let buf = "", on = false;
      const flush = () => { if (!buf) return; text.append(on ? el("b", "hit", buf) : document.createTextNode(buf)); buf = ""; };
      [...it.text].forEach((ch, k) => { const hit = set.has(k); if (hit !== on) { flush(); on = hit; } buf += ch; });
      flush();
    } else text.textContent = it.text;
    if (it.sub) text.append(el("span", "sub", it.sub));
    d.append(text);
    if (it.kbd) d.append(el("span", "kbd", it.kbd));
    const go = el("span", "go");
    go.append(ic("arrow-right", "sm"));
    d.append(go);
    d.onmousedown = (e) => { e.preventDefault(); pick(i, e.altKey); };
    list.append(d);
  });
  const s = list.querySelector(".sel");
  if (s) s.scrollIntoView({ block: "nearest" });
  reportSize();
}

let lastHeight = 0;
function reportSize() {
  // The overlay is opaque: keep it exactly as tall as the card.
  requestAnimationFrame(() => {
    const h = $("bar").offsetHeight; // layout size (ignores the open animation's scale)
    if (h !== lastHeight) { lastHeight = h; api("float_size", { height: h }); }
  });
}

function go(text, newTab) {
  api("navigate", { text, new_tab: newTab || mode === "new" || !S || S.active == null });
  close(false);
}

const ASK = {
  new_workspace: ["Workspace name", "Space"],
  profile_new: ["Profile name", ""],
    new_folder: ["Folder name", "Folder"],
  new_live_folder: ["Feed URL (RSS or Atom)", "https://"],
  shared_folder_new: ["Name for the shared folder", "Team links"],
  shared_folder_join: ["Path of the shared .dsurf.json file (or its folder)", ""],
  rename_tab: ["Tab name (empty = page title)", ""],
};

function runCommand(cmd) {
  if (cmd.startsWith("sort_tabs_")) { api("sort_tabs", { by: cmd.slice(10) }); close(false); return; }
  if (cmd === "import_browser") { close(false); api("open_settings", { pane: "import" }); return; }
  if (cmd === "show_history") {
    mode = "history";
    $("q").value = "";
    $("q").placeholder = "Search history";
    setMode("clock-counter-clockwise");
    api("history_recent");
    return;
  }
  if (ASK[cmd]) {
    const [label, value] = ASK[cmd];
    dsurf.open("ask", { label, value, cmd, args: {} });
    return;
  }
  close(false);
  api(cmd);
}

function pick(i, alt) {
  const it = items[i];
  if (it) it.run(alt);
}

function close(toContent = true) {
  api("float_close", { focus_content: toContent });
}

$("q").addEventListener("input", () => {
  sel = 0;
  const raw = $("q").value.trim();
  if (mode === "history" || (mode !== "command" && mode !== "ask" && mode !== "bookmarks" && raw && !raw.startsWith(">"))) requestHistory(raw);
  build();
});
$("q").addEventListener("keydown", (e) => {
  if (e.key === "ArrowDown") { sel = Math.min(sel + 1, items.length - 1); render(); e.preventDefault(); }
  else if (e.key === "ArrowUp") { sel = Math.max(sel - 1, 0); render(); e.preventDefault(); }
  else if (e.key === "Enter" && (e.ctrlKey || e.metaKey) && mode !== "ask" && $("q").value.trim() && !$("q").value.startsWith(">")) {
    e.preventDefault();
    api("agent_ask", { text: $("q").value.trim() });
    close(false);
  }
  else if (e.key === "Enter") {
    e.preventDefault();
    const raw = $("q").value.trim();
    // Typed text wins over the highlighted row unless the user moved to it.
    if (raw && !raw.startsWith(">") && mode !== "command" && mode !== "ask" && sel === 0 && items[0] && items[0].group === "Go") go(raw, e.altKey);
    else pick(sel, e.altKey);
  }
  else if (e.key === "Escape") { e.preventDefault(); close(); }
});
// Close when the user moves on (clicks the page or sidebar). Only once the
// bar really had focus: keys may be forwarded to it without OS focus.
let hadFocus = false;
window.addEventListener("focus", () => { hadFocus = true; });
// A click elsewhere in the window closes the bar; dsurf leaving the
// foreground (another app, a locked screen) does not (checked by dsurf).
window.addEventListener("blur", () => setTimeout(() => { if (hadFocus && !document.hasFocus()) api("float_close", { focus_content: false, blur: true }); }, 150));

window.dsurf = {
  update(state) {
    window.dsurfTheme && dsurfTheme.apply(state);
    S = state;
    build();
  },
      showHistory() { runCommand("show_history"); },
  webSuggest(q, list) {
    if (q !== $("q").value.trim()) return; // stale
    webFor = q;
    webHits = Array.isArray(list) ? list : [];
    build();
  },
  // Ctrl+Tab: cards of the tabs by recent use; dsurf moves the selection
  // and switches when Ctrl is let go.
  switcher(cards, i) {
    mode = "switch";
    showShare(null);
    $("field").hidden = $("list").hidden = $("hint").hidden = true;
    let box = $("switcher");
    if (!box) { box = el("div", ""); box.id = "switcher"; $("bar").append(box); }
    box.hidden = false;
    // A tab with no title yet reads as its site and page, not a raw URL.
    const host = (u) => (u || "").replace(/^https?:\/\/(www\.)?/, "").split(/[/?#]/)[0];
    const label = (t) => {
      const title = (t.title || "").trim();
      if (title && title !== t.url && !/^https?:\/\//.test(title)) return title;
      if (!t.url || /^dsurf:|localhost\/newtab|^about:blank/.test(t.url)) return "New tab";
      const rest = t.url.replace(/^https?:\/\/[^/]+/, "").replace(/^\/$/, "");
      let tail = rest;
      try { tail = decodeURIComponent(rest.replace(/\+/g, " ")); } catch (_) { /* keep as is */ }
      return host(t.url) + (tail ? " " + tail.slice(0, 80) : "");
    };
    const head = el("div", "sw-head", "Switch tab · Tab next · Shift+Tab back · let go of Ctrl to open");
    box.replaceChildren(head, ...cards.map((t, k) => {
      const c = el("button", "sw-card");
      c.type = "button";
      const fav = el("span", "sw-fav");
      fav.append(favicon(t));
      c.append(fav, el("span", "sw-title", label(t)), el("span", "sw-host", host(t.url)));
      c.onmousedown = (e) => { e.preventDefault(); api("switch_commit", { index: k }); };
      return c;
    }));
    this.switcherSel(i);
    reportSize();
  },
  switcherSel(i) {
    const box = $("switcher");
    if (!box) return;
    const rows = [...box.querySelectorAll(".sw-card")];
    rows.forEach((c, k) => c.classList.toggle("sel", k === i));
    const s = rows[i];
    if (s) s.scrollIntoView({ block: "nearest" });
  },
  keySheet(list) {
    keyList = Array.isArray(list) ? list : [];
    mode = "keys";
    setMode("keyboard");
    $("q").value = "";
    $("q").placeholder = "Search shortcuts";
    sel = 0;
    build();
    $("q").focus();
  },
  historyResults(q, list, marks) {
    if (mode !== "history" && q !== $("q").value.trim()) return; // stale
    historyFor = q;
    historyHits = Array.isArray(list) ? list : [];
    bookmarkHits = Array.isArray(marks) ? marks : [];
    build();
  },
  shareSheet(d) { showShare(d); },
  bookmarkFolder(d) {
    bmFolder = d;
    mode = "bookmarks";
    setMode("bookmarks-simple");
    $("q").value = "";
    $("q").placeholder = `Search in ${d.title}`;
    sel = 0;
    build();
    $("q").focus();
  },
  open(m, text) {
    mode = m;
    if ($("switcher")) $("switcher").hidden = true;
    showShare(null);
    if (m === "share") { $("field").hidden = $("list").hidden = $("hint").hidden = true; $("share").hidden = false; $("share").replaceChildren(); return; }
        if (m === "ask") {
      ask = text;
      text = ask.value || "";
    }
    $("q").type = m === "ask" && ask.secret ? "password" : "text";
    setMode(m === "command" ? "command" : m === "new" ? "plus" : m === "ask" ? "pencil-simple" : "magnifying-glass");
    $("q").placeholder = m === "ask" ? ask.label : m === "command" ? "Type a command" : m === "new" ? "New tab: search or enter address" : "Search, enter address, or type > for commands";
    $("q").value = text || "";
    sel = 0;
    build();
    $("q").focus();
    // Text handed over from the Start page keeps being typed; a page URL
    // is selected so typing replaces it.
    if (m === "new" && text) $("q").setSelectionRange(text.length, text.length);
    else $("q").select();
  },
};

function setMode(name) {
  const m = $("mode-icon");
  if (m.dataset.icon === name) return;
  m.dataset.icon = name;
  m.replaceChildren(ic(name));
}

// ---------------------------------------------------------------- share sheet
const TARGET_ICON = { email: "envelope-simple", x: "x-logo", bluesky: "butterfly", reddit: "reddit-logo", linkedin: "linkedin-logo",
  whatsapp: "whatsapp-logo", telegram: "telegram-logo" };
function showShare(d) {
  const box = $("share");
  if (!d) {
    box.hidden = true;
    $("field").hidden = $("list").hidden = $("hint").hidden = false;
    return;
  }
  mode = "share";
  $("field").hidden = $("list").hidden = $("hint").hidden = true;
  box.hidden = false;
  const qr = el("div", "qr");
  if (d.qr) qr.innerHTML = d.qr; // SVG generated by dsurf (rects only)
  const info = el("div", "info");
  const head = el("div", "head");
  const x = el("button", "close-x");
  x.append(ic("x", "sm"));
  x.onclick = () => close();
  head.append(ic("export", "lg"), el("span", "t", d.title || "Share page"), x);
  const url = el("div", "url");
  const copy = el("button", "btn primary");
  copy.append(ic("copy", "sm"), "Copy");
  copy.onclick = () => { api("copy_url"); close(); };
  url.append(el("span", "", d.url), copy);
  const targets = el("div", "targets");
  const mk = (id, name, icon, fn) => {
    const b = el("button", "target");
    b.append(ic(icon), el("span", "", name));
    b.onclick = fn;
    targets.append(b);
  };
  mk("md", "Markdown", "copy", () => { api("copy_url_markdown"); close(); });
  if (d.system) mk("sys", "More…", "share-network", () => { close(false); api("share_system"); });
  for (const t of d.targets || []) mk(t.id, t.name, TARGET_ICON[t.id] || "share-network", () => { close(false); api("share_to", { target: t.id }); });
  info.append(head, url, targets, el("div", "note", "Scan the code to open this page on your phone."));
  box.replaceChildren(qr, info);
  reportSize();
  copy.focus();
}
document.addEventListener("keydown", (e) => {
  if ((mode === "share" || mode === "switch") && e.key === "Escape") { e.preventDefault(); close(); }
});
window.addEventListener("load", () => setMode("magnifying-glass"));

api("float_ready");
