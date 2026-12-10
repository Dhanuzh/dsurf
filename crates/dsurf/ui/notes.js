// dsurf Notes: Markdown notes in folders, with tags, favourites, a
// formatting toolbar, live preview, autosave and version history. The files
// live in the notes folder (Documents/dsurf Notes); this page reads the list
// through dsurf.hub(data) and one note through dsurf.note(n).
"use strict";

const W = new URLSearchParams(location.search).get("w");
const $ = (id) => document.getElementById(id);
const ic = (n, c = "sm") => dsurfIcons.ic(n, c);
const LS = "dsurf.notes.view";
let H = null;
let saved = {};
try { saved = JSON.parse(localStorage.getItem(LS) || "{}"); } catch {}
let scope = saved.scope || "all"; // all|fav|recent|tasks|folder:<f>|tag:<t>
let mode = saved.mode || "write"; // write|split|preview
let q = "";
let ed = null; // {name, old, folder, title, text, dirty, savedAt}
let saveTimer = null;
let dragging = null;

function persist() { localStorage.setItem(LS, JSON.stringify({ scope, mode })); }
function api(cmd, args = {}) {
  fetch(`/api?w=${W}&c=${encodeURIComponent(JSON.stringify({ cmd, ...args }))}`).catch(() => {});
}
function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}
function btn(label, fn, cls = "btn small", icon, title) {
  const b = el("button", cls);
  if (icon) b.append(ic(icon));
  if (label) b.append(label);
  if (title) { b.title = title; b.setAttribute("aria-label", title); }
  b.onclick = (e) => { e.stopPropagation(); fn(e); };
  return b;
}
function ago(secs) {
  const d = new Date(secs * 1000), now = new Date();
  if (d.toDateString() === now.toDateString()) return d.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });
  const days = Math.round((now - d) / 86400e3);
  if (days < 7) return d.toLocaleDateString(undefined, { weekday: "short" });
  return d.toLocaleDateString(undefined, { month: "short", day: "numeric" });
}

// ------------------------------------------------------------ front matter

function splitFront(text) {
  const m = /^---\r?\n([\s\S]*?)\r?\n---\r?\n?/.exec(text);
  return m ? { front: m[1], body: text.slice(m[0].length) } : { front: null, body: text };
}
function tagsOf(text) {
  const out = [];
  const add = (t) => { t = t.trim().replace(/^["'#]+|["']+$/g, "").toLowerCase().replace(/[^\p{L}\p{N}_\-/]/gu, ""); if (t && !/^\d+$/.test(t) && !out.includes(t)) out.push(t); };
  const { front, body } = splitFront(text);
  if (front) { const m = /^tags:\s*(.*)$/m.exec(front); if (m) m[1].replace(/^\[|\]$/g, "").split(",").forEach(add); }
  let code = false;
  for (const l of body.split("\n")) {
    if (/^\s*```/.test(l)) { code = !code; continue; }
    if (code) continue;
    for (const m of l.matchAll(/(?:^|\s)#([\p{L}\p{N}_\-/]+)/gu)) add(m[1]);
  }
  return out;
}
// Tags added from the editor go into front matter, so the text stays clean.
function setFrontTags(text, tags) {
  const { front, body } = splitFront(text);
  const line = tags.length ? `tags: [${tags.join(", ")}]` : "";
  let f = front === null ? "" : front.split(/\r?\n/).filter((l) => !/^tags:/.test(l)).join("\n");
  f = [line, f].filter(Boolean).join("\n");
  return f ? `---\n${f}\n---\n${body}` : body;
}
function frontTags(text) {
  const { front } = splitFront(text);
  const m = front && /^tags:\s*(.*)$/m.exec(front);
  return m ? m[1].replace(/^\[|\]$/g, "").split(",").map((t) => t.trim().replace(/^#/, "").toLowerCase()).filter(Boolean) : [];
}

// ------------------------------------------------------------ navigation

function notes() { return (H && H.notes) || []; }
function inScope(n, sc = scope) {
  if (sc === "all") return true;
  if (sc === "fav") return n.favorite;
  if (sc === "recent") return n.modified > Date.now() / 1000 - 7 * 86400;
  if (sc === "tasks") return n.open_tasks > 0;
  if (sc.startsWith("folder:")) { const f = sc.slice(7); return n.folder === f || n.folder.startsWith(f + "/"); }
  if (sc.startsWith("tag:")) return (n.tags || []).includes(sc.slice(4));
  return true;
}
function navItem(id, name, icon, count, depth = 0) {
  const b = el("button", "lib-tab");
  b.setAttribute("aria-current", String(scope === id));
  b.setAttribute("aria-selected", String(scope === id));
  if (depth) b.style.paddingLeft = `${10 + depth * 14}px`;
  const i = el("span", "tic");
  i.append(ic(icon));
  b.append(i, el("span", "nm", name), el("span", "n", count ? String(count) : ""));
  b.onclick = () => { scope = id; persist(); render(); };
  if (id.startsWith("folder:") || id === "all") {
    const folder = id === "all" ? "" : id.slice(7);
    b.ondragover = (e) => { if (dragging) { e.preventDefault(); b.classList.add("drop"); } };
    b.ondragleave = () => b.classList.remove("drop");
    b.ondrop = (e) => { e.preventDefault(); b.classList.remove("drop"); if (dragging) api("note_move", { name: dragging, folder }); };
  }
  if (id.startsWith("folder:")) b.oncontextmenu = (e) => { e.preventDefault(); folderMenu(id.slice(7), b); };
  return b;
}
function renderNav() {
  const out = [
    navItem("all", "All notes", "notepad", notes().length),
    navItem("fav", "Favourites", "star", notes().filter((n) => n.favorite).length),
    navItem("recent", "Last 7 days", "clock-counter-clockwise", notes().filter((n) => inScope(n, "recent")).length),
    navItem("tasks", "With open to-dos", "check-square", notes().filter((n) => n.open_tasks > 0).length),
    el("div", "tk-sec", "Folders"),
  ];
  for (const f of (H && H.folders) || []) {
    const depth = f.split("/").length - 1;
    out.push(navItem("folder:" + f, f.split("/").pop(), "folder-simple", notes().filter((n) => inScope(n, "folder:" + f)).length, depth));
  }
  out.push(btn("New folder", newFolder, "btn ghost small tk-newlist", "plus"));
  const tags = new Map();
  for (const n of notes()) for (const t of n.tags || []) tags.set(t, (tags.get(t) || 0) + 1);
  if (tags.size) {
    out.push(el("div", "tk-sec", "Tags"));
    for (const [t, c] of [...tags.entries()].sort((a, b) => b[1] - a[1]).slice(0, 30)) out.push(navItem("tag:" + t, "#" + t, "hash", c));
  }
  out.push(el("span", "grow"));
  const foot = el("div", "lib-foot");
  foot.append(btn("Open notes folder", () => api("notes_folder"), "btn ghost small", "folder-open"));
  foot.append(el("span", "", "Plain Markdown files: any editor can open them."));
  out.push(foot);
  $("nav").replaceChildren(...out);
}
function newFolder() {
  const parent = scope.startsWith("folder:") ? scope.slice(7) : "";
  const name = prompt(parent ? `New folder in ${parent}` : "New folder");
  if (!name || !name.trim()) return;
  const f = (parent ? parent + "/" : "") + name.trim();
  api("note_folder_new", { folder: f });
  scope = "folder:" + f;
  persist();
}
function folderMenu(f, anchor) {
  popMenu(anchor, [
    ["New note here", () => openNew(f)],
    ["New folder inside…", () => { const n = prompt(`New folder in ${f}`); if (n && n.trim()) api("note_folder_new", { folder: f + "/" + n.trim() }); }],
    ["Rename…", () => {
      const to = prompt("Rename folder", f.split("/").pop());
      if (!to || !to.trim()) return;
      const parent = f.includes("/") ? f.slice(0, f.lastIndexOf("/") + 1) : "";
      api("note_folder_rename", { from: f, to: parent + to.trim() });
      if (scope === "folder:" + f) { scope = "folder:" + parent + to.trim(); persist(); }
    }],
    ["Delete (only if empty)", () => api("note_folder_delete", { folder: f })],
  ]);
}
function popMenu(anchor, items) {
  document.querySelector(".menu-pop")?.remove();
  const m = el("div", "menu-pop");
  for (const [label, fn] of items) { const b = el("button", "", label); b.onclick = () => { m.remove(); fn(); }; m.append(b); }
  const r = anchor.getBoundingClientRect();
  m.style.top = `${r.bottom + 2}px`;
  m.style.left = `${Math.min(r.left + 20, innerWidth - 220)}px`;
  document.body.append(m);
  setTimeout(() => document.addEventListener("click", () => m.remove(), { once: true }), 0);
}

// ------------------------------------------------------------ list

function visible() {
  const ql = q.toLowerCase().trim();
  return notes().filter((n) => inScope(n) && (!ql
    || n.title.toLowerCase().includes(ql)
    || (n.preview || "").toLowerCase().includes(ql)
    || n.folder.toLowerCase().includes(ql)
    || (n.tags || []).some((t) => ql.replace(/^#/, "") === t || t.includes(ql.replace(/^#/, "")))))
    .sort((a, b) => (scope === "fav" ? 0 : 0) || b.modified - a.modified);
}
function scopeTitle() {
  return { all: "All notes", fav: "Favourites", recent: "Last 7 days", tasks: "With open to-dos" }[scope]
    || (scope.startsWith("folder:") ? scope.slice(7).split("/").pop() : "#" + scope.slice(4));
}
function renderList() {
  const head = el("div", "nt-lhead");
  head.append(el("h2", "", scopeTitle()), el("span", "n", String(visible().length)));
  const out = [head];
  const list = visible();
  if (!list.length) {
    const e = el("div", "tk-empty");
    e.append(ic("notepad", "xl"), el("div", "", q ? "No notes match." : "No notes here yet."),
      btn("New note", () => openNew(), "btn small", "plus"));
    out.push(e);
  }
  for (const n of list) {
    const r = el("div", "nt-item" + (ed && ed.old === n.name ? " sel" : ""));
    r.tabIndex = 0;
    r.setAttribute("role", "button");
    r.draggable = true;
    r.ondragstart = () => { dragging = n.name; };
    r.ondragend = () => { dragging = null; };
    const top = el("div", "nt-it");
    top.append(el("span", "nt-t", n.title));
    if (n.favorite) { const s = el("span", "nt-star"); s.append(ic("star-fill")); top.append(s); }
    const meta = el("div", "nt-im");
    meta.append(el("span", "", ago(n.modified)));
    if (n.folder && !scope.startsWith("folder:")) { const f = el("span", "nt-f"); f.append(ic("folder-simple"), n.folder); meta.append(f); }
    if (n.open_tasks) { const t = el("span"); t.append(ic("check-square"), String(n.open_tasks)); meta.append(t); }
    r.append(top, el("div", "nt-p", n.preview || "Empty note"), meta);
    if ((n.tags || []).length) { const tg = el("div", "nt-tags"); for (const t of n.tags.slice(0, 4)) tg.append(el("span", "tk-tag", "#" + t)); r.append(tg); }
    r.onclick = () => openNote(n.name);
    r.onkeydown = (e) => { if (e.key === "Enter") openNote(n.name); };
    out.push(r);
  }
  $("list").replaceChildren(...out);
}

// ------------------------------------------------------------ editor

function openNote(name) {
  if (ed && ed.old === name) return;
  flush();
  api("note_read", { name });
}
function openNew(folder) {
  flush();
  const f = folder !== undefined ? folder : scope.startsWith("folder:") ? scope.slice(7) : "";
  const tag = scope.startsWith("tag:") ? scope.slice(4) : "";
  ed = { name: "", old: "", folder: f, title: "", text: tag ? `---\ntags: [${tag}]\n---\n` : "", dirty: false, savedAt: 0 };
  render();
  setTimeout(() => $("nt-title")?.focus(), 30);
}
function queue() { if (!ed) return; ed.dirty = true; status(); clearTimeout(saveTimer); saveTimer = setTimeout(flush, 700); }
function flush(extra = {}) {
  clearTimeout(saveTimer);
  if (!ed || (!ed.dirty && !extra.force)) return;
  if (!ed.text.trim() && !ed.title.trim() && !ed.old) return;
  api("note_save", { name: ed.title.trim() || "", folder: ed.folder, old: ed.old || "", text: ed.text, snapshot: !!extra.snapshot });
  ed.dirty = false;
}
function status() {
  const s = $("nt-status");
  if (!s || !ed) return;
  const words = splitFront(ed.text).body.split(/\s+/).filter(Boolean).length;
  s.textContent = `${words} word${words === 1 ? "" : "s"} · ${ed.dirty ? "Saving…" : ed.old ? "Saved" : "Not saved yet"}`;
}

const TOOLS = [
  ["H1", "Heading 1", () => linePrefix("# ")],
  ["H2", "Heading 2", () => linePrefix("## ")],
  ["H3", "Heading 3", () => linePrefix("### ")],
  "|",
  ["text-b", "Bold (Ctrl+B)", () => wrap("**", "**"), "B"],
  ["text-i", "Italic (Ctrl+I)", () => wrap("*", "*"), "I"],
  ["text-s", "Strikethrough", () => wrap("~~", "~~"), "S"],
  ["code", "Inline code", () => wrap("`", "`")],
  "|",
  ["list", "Bulleted list", () => linePrefix("- ")],
  ["numbered", "Numbered list", () => linePrefix("1. "), "1."],
  ["check-square", "Checklist", () => linePrefix("- [ ] ")],
  ["quote", "Quote", () => linePrefix("> "), "❝"],
  "|",
  ["terminal-window", "Code block", () => wrap("\n```\n", "\n```\n")],
  ["link-simple", "Link (Ctrl+K)", () => link()],
  ["squares-four", "Table", () => insert("\n| Column | Column |\n| --- | --- |\n|  |  |\n")],
  ["minus", "Divider", () => insert("\n---\n")],
];
function ta() { return $("nt-text"); }
function edit(fn) {
  const t = ta();
  if (!t) return;
  t.focus();
  const [a, b] = [t.selectionStart, t.selectionEnd];
  const r = fn(t.value, a, b);
  t.setRangeText(r.text, r.from, r.to, "end");
  if (r.selA !== undefined) t.setSelectionRange(r.selA, r.selB);
  t.dispatchEvent(new Event("input"));
}
function wrap(pre, post) {
  edit((v, a, b) => {
    const sel = v.slice(a, b);
    if (sel.startsWith(pre) && sel.endsWith(post) && sel.length >= pre.length + post.length) return { text: sel.slice(pre.length, sel.length - post.length), from: a, to: b };
    return { text: pre + sel + post, from: a, to: b, selA: a + pre.length, selB: a + pre.length + sel.length };
  });
}
function insert(s) { edit((v, a, b) => ({ text: s, from: a, to: b })); }
function linePrefix(p) {
  edit((v, a, b) => {
    const start = v.lastIndexOf("\n", a - 1) + 1;
    const endI = v.indexOf("\n", b);
    const end = endI < 0 ? v.length : endI;
    const lines = v.slice(start, end).split("\n");
    const all = lines.every((l) => l.startsWith(p));
    const strip = (l) => l.replace(/^(#{1,6} |- \[[ xX]\] |- |\d+\. |> )/, "");
    const out = lines.map((l, i) => (all ? l.slice(p.length) : (p === "1. " ? `${i + 1}. ` : p) + strip(l))).join("\n");
    return { text: out, from: start, to: end, selA: start, selB: start + out.length };
  });
}
function link() {
  edit((v, a, b) => {
    const sel = v.slice(a, b) || "link";
    const url = /^https?:\/\//.test(sel) ? sel : "https://";
    const text = /^https?:\/\//.test(sel) ? "link" : sel;
    const s = `[${text}](${url})`;
    return { text: s, from: a, to: b, selA: a + text.length + 3, selB: a + s.length - 1 };
  });
}
// Enter continues a list; Tab indents list items.
function onKey(e) {
  const t = e.target;
  if ((e.ctrlKey || e.metaKey) && !e.shiftKey) {
    const k = e.key.toLowerCase();
    if (k === "b") { e.preventDefault(); wrap("**", "**"); return; }
    if (k === "i") { e.preventDefault(); wrap("*", "*"); return; }
    if (k === "k") { e.preventDefault(); link(); return; }
    if (k === "s") { e.preventDefault(); flush({ force: true }); return; }
  }
  if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
    const v = t.value, a = t.selectionStart;
    const start = v.lastIndexOf("\n", a - 1) + 1;
    const line = v.slice(start, a);
    const m = /^(\s*)(- \[[ xX]\] |- |\* |(\d+)\. |> )/.exec(line);
    if (m) {
      e.preventDefault();
      if (line.trim() === m[2].trim()) { t.setRangeText("", start, a, "end"); t.dispatchEvent(new Event("input")); return; }
      let next = m[2];
      if (m[3]) next = `${Number(m[3]) + 1}. `;
      if (next.startsWith("- [")) next = "- [ ] ";
      t.setRangeText("\n" + m[1] + next, a, t.selectionEnd, "end");
      t.dispatchEvent(new Event("input"));
    }
  } else if (e.key === "Tab") {
    const v = t.value, a = t.selectionStart;
    const start = v.lastIndexOf("\n", a - 1) + 1;
    if (/^\s*(- |\* |\d+\. )/.test(v.slice(start))) {
      e.preventDefault();
      if (e.shiftKey) { if (v.startsWith("  ", start)) { t.setRangeText("", start, start + 2, "preserve"); t.setSelectionRange(a - 2, a - 2); } }
      else { t.setRangeText("  ", start, start, "preserve"); t.setSelectionRange(a + 2, a + 2); }
      t.dispatchEvent(new Event("input"));
    }
  }
}
function preview() {
  const box = el("div", "nt-preview md");
  const { body } = splitFront(ed.text);
  box.append(dsurfMarkdown(body, (u) => api("open_url", { url: u, new_tab: true })));
  // Clicking a checklist box ticks it in the text.
  [...box.querySelectorAll("li.task .box")].forEach((b, i) => {
    b.style.cursor = "pointer";
    b.onclick = () => {
      let n = -1;
      const off = ed.text.length - body.length;
      const nb = body.replace(/^(\s*[-*] )\[([ xX])\]/gm, (m, pre, x) => { n += 1; return n === i ? `${pre}[${x === " " ? "x" : " "}]` : m; });
      ed.text = ed.text.slice(0, off) + nb;
      queue();
      renderEditor();
    };
  });
  return box;
}
function renderEditor() {
  const pane = $("editor");
  if (!ed) {
    const e = el("div", "nt-blank");
    e.append(ic("notepad", "xl"), el("div", "", "Pick a note or start a new one."),
      el("div", "muted", "Ctrl+N new note · / search · Ctrl+B, Ctrl+I, Ctrl+K while writing"),
      btn("New note", () => openNew(), "btn primary", "plus"));
    pane.replaceChildren(e);
    return;
  }
  const top = el("div", "nt-top");
  const folder = el("select", "input nt-folder");
  folder.setAttribute("aria-label", "Folder");
  for (const f of ["", ...((H && H.folders) || [])]) { const o = el("option", "", f || "No folder"); o.value = f; if (f === ed.folder) o.selected = true; folder.append(o); }
  folder.onchange = () => { ed.folder = folder.value; ed.dirty = true; flush({ force: true }); };
  const fav = notes().find((n) => n.name === ed.old)?.favorite;
  const star = btn("", () => { if (ed.old) api("note_favorite", { name: ed.old, on: !fav }); }, "icon-btn" + (fav ? " on" : ""), fav ? "star-fill" : "star", fav ? "Remove from favourites" : "Add to favourites");
  star.disabled = !ed.old;
  const views = el("div", "seg");
  for (const [v, label, icon] of [["write", "Write", "pencil-simple"], ["split", "Split", "columns"], ["preview", "Preview", "eye"]]) {
    const b = el("button");
    b.append(ic(icon), label);
    b.setAttribute("aria-pressed", String(mode === v));
    b.onclick = () => { mode = v; persist(); renderEditor(); };
    views.append(b);
  }
  top.append(folder, star, el("span", "grow"), views,
    btn("", () => { if (ed.old) api("note_history", { name: ed.old }); }, "icon-btn", "clock-counter-clockwise", "Version history"),
    btn("", (e) => popMenu(e.currentTarget, [
      ["Copy as Markdown", () => navigator.clipboard?.writeText(ed.text).then(() => toast("Copied"))],
      ["Make a task from this note", () => api("task_add", { text: ed.title || "Note", extra: { notes: splitFront(ed.text).body.slice(0, 4000) } }) || toast("Added to Tasks")],
      ["Open notes folder", () => api("notes_folder")],
      ["Delete note", () => { if (ed.old && confirm(`Move “${ed.title || ed.old}” to the trash?`)) { api("note_delete", { name: ed.old }); ed = null; render(); } }],
    ]), "icon-btn", "dots-three", "More"));
  const title = el("input", "nt-title");
  title.id = "nt-title";
  title.placeholder = "Title";
  title.value = ed.title;
  title.setAttribute("aria-label", "Title");
  title.oninput = () => { ed.title = title.value; queue(); };
  title.onkeydown = (e) => { if (e.key === "Enter") { e.preventDefault(); ta()?.focus(); } };
  // Tags (front matter) + inline tags.
  const tags = el("div", "tk-tags nt-tagrow");
  const ft = frontTags(ed.text);
  for (const t of tagsOf(ed.text)) {
    const c = el("span", "tk-tag removable", "#" + t);
    if (ft.includes(t)) c.append(btn("", () => { ed.text = setFrontTags(ed.text, ft.filter((x) => x !== t)); queue(); renderEditor(); }, "tk-x", "x", `Remove ${t}`));
    tags.append(c);
  }
  const addTag = el("input", "tk-tagadd");
  addTag.placeholder = "Add tag";
  addTag.setAttribute("aria-label", "Add tag");
  addTag.onkeydown = (e) => {
    if ((e.key === "Enter" || e.key === ",") && addTag.value.trim()) {
      e.preventDefault();
      const t = addTag.value.trim().replace(/^#/, "").toLowerCase();
      if (!ft.includes(t)) { ed.text = setFrontTags(ed.text, [...ft, t]); queue(); renderEditor(); setTimeout(() => $("editor").querySelector(".tk-tagadd")?.focus(), 0); }
    }
  };
  tags.append(addTag);
  const tools = el("div", "nt-tools");
  tools.setAttribute("role", "toolbar");
  tools.setAttribute("aria-label", "Formatting");
  for (const t of TOOLS) {
    if (t === "|") { tools.append(el("span", "nt-sep")); continue; }
    const [icon, label, fn, glyph] = t;
    const b = el("button", "nt-tool");
    b.title = label;
    b.setAttribute("aria-label", label);
    if (/^H\d$/.test(icon) || glyph) b.append(el("span", "g " + (glyph === "B" ? "b" : glyph === "I" ? "i" : glyph === "S" ? "s" : ""), glyph || icon));
    else b.append(ic(icon));
    b.onmousedown = (e) => e.preventDefault();
    b.onclick = () => { if (mode === "preview") { mode = "write"; renderEditor(); } fn(); };
    tools.append(b);
  }
  const body = el("div", "nt-body " + mode);
  if (mode !== "preview") {
    const t = el("textarea", "nt-text");
    t.id = "nt-text";
    t.value = ed.text;
    t.placeholder = "Write in Markdown…  # heading, - list, - [ ] to-do, **bold**";
    t.spellcheck = true;
    t.oninput = () => { ed.text = t.value; queue(); if (mode === "split") { const p = body.querySelector(".nt-preview"); if (p) p.replaceWith(preview()); } };
    t.onkeydown = onKey;
    body.append(t);
  }
  if (mode !== "write") body.append(preview());
  const foot = el("div", "nt-foot");
  const st = el("span", "", "");
  st.id = "nt-status";
  foot.append(st, el("span", "grow"), el("span", "muted", ed.old ? (ed.folder ? ed.folder + " / " : "") + (ed.title || ed.old.split("/").pop()) + ".md" : ""));
  const keep = document.activeElement && document.activeElement.id === "nt-text" ? [document.activeElement.selectionStart, document.activeElement.selectionEnd, document.activeElement.scrollTop] : null;
  pane.replaceChildren(top, title, tags, mode === "preview" ? el("span") : tools, body, foot);
  if (keep && ta()) { ta().focus(); ta().setSelectionRange(keep[0], keep[1]); ta().scrollTop = keep[2]; }
  status();
}

// ------------------------------------------------------------ history

function showHistory(data) {
  const card = $("modal-card");
  const head = el("div", "nt-mhead");
  head.append(el("h3", "", "Version history"), el("span", "grow"), btn("", closeModal, "icon-btn", "x", "Close"));
  const list = el("div", "nt-versions");
  const view = el("div", "nt-vview md");
  view.append(el("div", "muted", data.list.length ? "Pick a version to see it." : "No earlier versions yet. dsurf keeps one every 10 minutes while you edit (the last 20)."));
  for (const v of data.list) {
    const b = el("button", "nt-ver");
    b.append(el("span", "", new Date(v.at * 1000).toLocaleString(undefined, { month: "short", day: "numeric", hour: "numeric", minute: "2-digit" })), el("span", "muted", `${v.words} words`));
    b.onclick = () => { list.querySelectorAll(".nt-ver").forEach((x) => x.classList.remove("on")); b.classList.add("on"); api("note_history_read", { name: data.name, at: v.at }); };
    list.append(b);
  }
  const body = el("div", "nt-mbody");
  body.append(list, view);
  card.replaceChildren(head, body);
  $("modal").hidden = false;
}
function showVersion(v) {
  const view = $("modal-card").querySelector(".nt-vview");
  if (!view) return;
  const restore = btn("Restore this version", () => {
    if (!ed || ed.old !== v.name) return;
    ed.text = v.text;
    ed.dirty = true;
    flush({ force: true, snapshot: true }); // the current text is kept as a version first
    closeModal();
    renderEditor();
    toast("Restored. The text it replaced is in the history.");
  }, "btn primary small", "arrow-counter-clockwise");
  view.replaceChildren(restore, dsurfMarkdown(splitFront(v.text).body, () => {}));
}
function closeModal() { $("modal").hidden = true; }
$("modal").onclick = (e) => { if (e.target === $("modal")) closeModal(); };

// ------------------------------------------------------------ render

function render() {
  if (!H) return;
  renderNav();
  renderList();
  const a = document.activeElement;
  const typing = a && (a.id === "nt-text" || a.id === "nt-title" || a.classList.contains("tk-tagadd"));
  if (!typing || !$("editor").contains(a)) renderEditor();
}
let toastTimer = null;
function toast(t) {
  $("toast").replaceChildren(ic("check-circle"), el("span", "", t));
  $("toast").hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { $("toast").hidden = true; }, 2400);
}

$("search").oninput = () => { q = $("search").value; renderList(); };
$("new").onclick = () => openNew();
$("close").onclick = () => { flush(); dsurfClosePage(api); };
addEventListener("beforeunload", () => flush());
document.addEventListener("keydown", (e) => {
  const typing = e.target.matches("input, textarea, select");
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "n") { e.preventDefault(); openNew(); return; }
  if (e.key === "Escape") {
    if (!$("modal").hidden) { closeModal(); return; }
    if (typing) { e.target.blur(); return; }
    flush();
    dsurfClosePage(api, true);
    return;
  }
  if (typing) return;
  if (e.key === "/") { e.preventDefault(); $("search").focus(); }
});

window.dsurf = {
  update(state) { dsurfTheme.apply(state); },
  hub(data) {
    H = data;
    if (ed && ed.old && !notes().some((n) => n.name === ed.old) && !ed.dirty) ed = null; // deleted elsewhere
    render();
  },
  note(n) {
    flush();
    const title = n.title !== undefined ? n.title : "";
    ed = { name: n.name || "", old: n.name || "", folder: n.folder || "", title, text: n.text || "", dirty: false, savedAt: 0 };
    if (!n.name) { // a new note from a page: not saved yet
      ed.folder = scope.startsWith("folder:") ? scope.slice(7) : "";
      ed.dirty = true;
      queue();
    }
    renderList();
    renderEditor();
    setTimeout(() => { const t = ta(); if (t && !n.name) { t.focus(); t.setSelectionRange(t.value.length, t.value.length); } }, 30);
  },
  noteSaved(name) {
    if (!ed) return;
    ed.old = name;
    const i = name.lastIndexOf("/");
    if (!ed.title.trim()) ed.title = name.slice(i + 1);
    status();
  },
  noteMoved(from, to) { if (ed && ed.old === from) { ed.old = to; const i = to.lastIndexOf("/"); ed.folder = i < 0 ? "" : to.slice(0, i); renderEditor(); } },
  noteHistory: showHistory,
  noteVersion: showVersion,
  toast,
};
api("notes_ready");
