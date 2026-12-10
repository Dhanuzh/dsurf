// dsurf Notes, Tasks and Focus panel (docked on the right).
"use strict";

const W = new URLSearchParams(location.search).get("w");
const $ = (id) => document.getElementById(id);
const ic = (n, c) => dsurfIcons.ic(n, c);
let H = null; // hub data
let pane = "notes";
let editing = null; // {name, old, text, preview}
let saveTimer = null;
let tick = null;

function api(cmd, args = {}) {
  fetch(`/api?w=${W}&c=${encodeURIComponent(JSON.stringify({ cmd, ...args }))}`).catch(() => {});
}
function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}
function btn(label, fn, cls = "btn", icon) {
  const b = el("button", cls);
  if (icon) b.append(ic(icon, "sm"));
  if (label) b.append(label);
  b.onclick = fn;
  return b;
}
function ago(secs) {
  const d = new Date(secs * 1000), now = new Date();
  return d.toDateString() === now.toDateString()
    ? d.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" })
    : d.toLocaleDateString(undefined, { month: "short", day: "numeric" });
}
function dur(s) {
  if (s < 60) return `${s}s`;
  const m = Math.round(s / 60);
  return m < 60 ? `${m} min` : `${Math.floor(m / 60)} h ${m % 60} min`;
}

// ---------------------------------------------------------------- notes
function notesView() {
  if (editing) return editorView();
  const head = el("div", "hub-row");
  head.append(btn("New note", () => openEditor({ name: "", text: "" }), "btn primary", "plus"),
    btn("From this page", () => api("note_from_page"), "btn", "link-simple"),
    el("span", "grow"),
    btn("", () => api("open_notes"), "icon-btn", "arrow-square-out"),
    btn("", () => api("notes_folder"), "icon-btn", "folder-open"));
  head.lastChild.title = `Open the notes folder (${H.notes_dir})`;
  head.lastChild.previousSibling.title = "Open Notes (folders, tags, history)";
  const out = [head];
  if (!H.notes.length) {
    const e = el("div", "hub-empty");
    e.append(ic("notepad", "xl"), el("div", "", "No notes yet."), el("div", "muted", "Notes are Markdown files in your Documents folder, so any editor can open them."));
    out.push(e);
    return out;
  }
  const list = el("div", "note-list");
  for (const n of H.notes) {
    const r = el("button", "note-item");
    const t = el("div", "nt");
    t.append(el("div", "n", n.name), el("div", "p", n.preview || "Empty note"));
    r.append(t, el("span", "when", ago(n.modified)));
    r.onclick = () => api("note_read", { name: n.name });
    list.append(r);
  }
  out.push(list);
  return out;
}

function openEditor(n) {
  editing = { name: n.name, old: n.name, text: n.text, preview: false };
  render();
  setTimeout(() => $("note-text")?.focus(), 30);
}

function editorView() {
  const top = el("div", "hub-row");
  top.append(btn("", () => { flushSave(); editing = null; render(); }, "icon-btn", "caret-left"));
  const name = el("input", "input note-name");
  name.value = editing.name;
  name.placeholder = "Title (from the first line if empty)";
  name.oninput = () => { editing.name = name.value; queueSave(); };
  top.append(name,
    btn("", () => { editing.preview = !editing.preview; render(); }, "icon-btn" + (editing.preview ? " on" : ""), "eye"),
    btn("", () => { if (editing.old) api("note_delete", { name: editing.old }); editing = null; render(); }, "icon-btn danger", "trash"));
  top.children[2].title = "Preview";
  top.children[3].title = "Delete note";
  const out = [top];
  if (editing.preview) {
    const p = dsurfMarkdown(editing.text, (url) => api("open_url", { url, new_tab: true }));
    p.classList.add("note-preview");
    out.push(p);
  } else {
    const ta = el("textarea", "input note-text");
    ta.id = "note-text";
    ta.value = editing.text;
    ta.placeholder = "Write in Markdown…";
    ta.spellcheck = true;
    ta.oninput = () => { editing.text = ta.value; queueSave(); };
    out.push(ta);
  }
  out.push(el("div", "muted small", "Saved automatically."));
  return out;
}

function queueSave() { clearTimeout(saveTimer); saveTimer = setTimeout(flushSave, 700); }
function flushSave() {
  clearTimeout(saveTimer);
  if (!editing || (!editing.text.trim() && !editing.old)) return;
  api("note_save", { name: editing.name || "", old: editing.old || "", text: editing.text });
}

// ---------------------------------------------------------------- tasks
function tasksView() {
  const form = el("form", "task-add");
  const input = el("input", "input");
  input.placeholder = "Add a task… e.g. call Anna tomorrow 3pm";
  const chip = el("span", "due-chip");
  const link = el("label", "link-toggle");
  const cb = el("input");
  cb.type = "checkbox";
  link.append(cb, ic("link-simple", "sm"));
  link.title = "Link the page you are on";
  input.oninput = () => {
    const r = dsurfWhen.parse(input.value);
    chip.textContent = r.due ? dsurfWhen.label(r.due) : "";
    chip.hidden = !r.due;
  };
  chip.hidden = true;
  form.append(input, chip, link);
  const full = btn("Open Tasks", () => api("open_tasks"), "btn ghost small hub-full", "arrow-square-out");
  full.title = "Lists, tags, steps, repeats and the week view";
  form.onsubmit = (e) => {
    e.preventDefault();
    if (!input.value.trim()) return;
    const r = dsurfWhen.parse(input.value);
    api("task_add", { text: r.text, due: r.due, link: cb.checked });
    input.value = "";
    chip.hidden = true;
  };
  setTimeout(() => input.focus(), 30);
  const now = Math.floor(Date.now() / 1000);
  const endToday = Math.floor(new Date(new Date().setHours(23, 59, 59, 999)).getTime() / 1000);
  const groups = [
    ["Overdue", (t) => !t.done && t.due && t.due < now],
    ["Today", (t) => !t.done && t.due && t.due >= now && t.due <= endToday],
    ["Upcoming", (t) => !t.done && t.due > endToday],
    ["Someday", (t) => !t.done && !t.due],
    ["Done", (t) => t.done],
  ];
  const out = [form, full];
  if (!H.tasks.length) {
    const e = el("div", "hub-empty");
    e.append(ic("check-square", "xl"), el("div", "", "Nothing to do."), el("div", "muted", "Write tasks the way you would say them. Work's next steps can be added here too."));
    out.push(e);
    return out;
  }
  for (const [name, f] of groups) {
    const items = H.tasks.filter(f).sort((a, b) => (a.due || 9e12) - (b.due || 9e12));
    if (!items.length) continue;
    const h = el("div", "task-group " + name.toLowerCase());
    h.append(el("span", "", name), el("span", "n", String(items.length)));
    if (name === "Done") h.append(el("span", "grow"), btn("Clear", () => api("tasks_clear_done"), "btn ghost small"));
    out.push(h);
    for (const t of items) {
      const r = el("div", "task-row" + (t.done ? " done" : "") + (name === "Overdue" ? " late" : ""));
      const box = el("input");
      box.type = "checkbox";
      box.checked = t.done;
      box.onchange = () => api("task_toggle", { id: t.id, next_due: t.repeat && !t.done ? dsurfWhen.next(t.due, t.repeat) : undefined });
      const body = el("div", "tb");
      body.append(el("div", "tt", t.text));
      const meta = el("div", "tm");
      if (t.due) meta.append(ic("calendar-blank", "xs"), dsurfWhen.label(t.due));
      if (t.repeat) meta.append(ic("arrows-clockwise", "xs"));
      if (t.priority === 3) meta.append(el("span", "hub-high", "High"));
      for (const g of t.tags || []) meta.append(el("span", "hub-tag", "#" + g));
      if (t.subtasks && t.subtasks.length) meta.append(`${t.subtasks.filter((s) => s.done).length}/${t.subtasks.length}`);
      if (t.url) {
        const a = el("a", "", t.url.startsWith("work:") ? "Work" : t.url.replace(/^https?:\/\/(www\.)?/, "").slice(0, 40));
        a.href = "#";
        a.onclick = (e) => { e.preventDefault(); t.url.startsWith("work:") ? (api("open_work"), api("work_select", { work: Number(t.url.slice(5)) })) : api("open_url", { url: t.url, new_tab: true }); };
        meta.append(a);
      }
      if (meta.childNodes.length) body.append(meta);
      const del = btn("", () => api("task_delete", { id: t.id }), "icon-btn x", "x");
      r.append(box, body, del);
      out.push(r);
    }
  }
  return out;
}

// ---------------------------------------------------------------- focus
function focusView() {
  const f = H.focus;
  const now = Math.floor(Date.now() / 1000);
  const out = [];
  const card = el("div", "focus-card" + (f.until > now ? " on" : ""));
  if (f.until > now) {
    const left = f.until - now;
    const big = el("div", "focus-time", `${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")}`);
    big.id = "focus-time";
    card.append(el("div", "focus-label", "Focus round"), big,
      el("div", "muted", `${f.sites.length} site${f.sites.length === 1 ? "" : "s"} paused until ${new Date(f.until * 1000).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" })}`),
      btn("Stop", () => api("focus_stop"), "btn", "stop"));
  } else {
    card.append(el("div", "focus-label", "Start a focus round"), el("div", "muted", "The sites below stay closed until it ends."));
    const row = el("div", "focus-presets");
    for (const m of [25, 50, 90]) row.append(btn(`${m} min`, () => api("focus_start", { minutes: m, sites: f.sites }), "btn primary"));
    card.append(row);
  }
  out.push(card);
  out.push(el("div", "task-group", "Sites to pause"));
  const chips = el("div", "site-chips");
  for (const s of f.sites) {
    const c = el("span", "site-chip", s);
    const x = el("button");
    x.append(ic("x", "xs"));
    x.onclick = () => { H.focus.sites = f.sites.filter((y) => y !== s); render(); if (f.until > now) api("focus_start", { minutes: Math.ceil((f.until - now) / 60), sites: H.focus.sites }); };
    c.append(x);
    chips.append(c);
  }
  const add = el("input", "input small");
  add.placeholder = "Add a site…";
  add.onkeydown = (e) => {
    if (e.key !== "Enter" || !add.value.trim()) return;
    const host = add.value.trim().replace(/^https?:\/\//, "").replace(/^www\./, "").split("/")[0].toLowerCase();
    if (!f.sites.includes(host)) H.focus.sites = [...f.sites, host];
    render();
  };
  chips.append(add);
  out.push(chips);
  const T = H.time;
  out.push(el("div", "task-group", `Today · ${dur(T.total)}`));
  if (!T.today.length) out.push(el("div", "muted small pad", "Time on sites shows up here as you browse (kept on this device only)."));
  const max = Math.max(1, ...T.today.map((x) => x.secs));
  for (const x of T.today) {
    const r = el("div", "time-row");
    const bar = el("div", "time-bar");
    const fill = el("i");
    fill.style.width = Math.max(3, (100 * x.secs) / max) + "%";
    bar.append(fill);
    r.append(el("span", "th", x.host), bar, el("span", "ts", dur(x.secs)));
    out.push(r);
  }
  if (T.week.length > 1) {
    out.push(el("div", "task-group", "Last days"));
    const wk = el("div", "week");
    const wmax = Math.max(1, ...T.week.map((d) => d.secs));
    for (const d of [...T.week].reverse()) {
      const c = el("div", "wday");
      const b = el("i");
      b.style.height = Math.max(4, (60 * d.secs) / wmax) + "px";
      c.title = `${d.day}: ${dur(d.secs)}`;
      c.append(b, el("span", "", new Date(d.day + "T12:00").toLocaleDateString(undefined, { weekday: "narrow" })));
      wk.append(c);
    }
    out.push(wk);
  }
  return out;
}

// ---------------------------------------------------------------- render
function render() {
  if (!H) return;
  for (const b of $("hub-tabs").children) b.setAttribute("aria-pressed", String(b.dataset.pane === pane));
  const v = { notes: notesView, tasks: tasksView, focus: focusView }[pane]();
  $("pane").replaceChildren(...v);
  clearInterval(tick);
  if (pane === "focus" && H.focus.until > Date.now() / 1000) {
    tick = setInterval(() => {
      const left = H.focus.until - Math.floor(Date.now() / 1000);
      const t = $("focus-time");
      if (left <= 0) { clearInterval(tick); api("hub_ready"); return; }
      if (t) t.textContent = `${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")}`;
    }, 1000);
  }
}

for (const b of $("hub-tabs").children) b.onclick = () => { flushSave(); editing = null; pane = b.dataset.pane; render(); };
$("close").onclick = () => { flushSave(); api("dock_close"); };
document.addEventListener("keydown", (e) => { if (e.key === "Escape" && !editing) api("dock_close"); });

let toastTimer = null;
window.dsurf = {
  update(state) { dsurfTheme.apply(state); },
  hub(data) {
    const typing = document.activeElement && document.activeElement.matches("textarea, input.note-name");
    H = data;
    if (data.pane) { pane = data.pane; editing = null; }
    if (typing && editing) return; // keep the editor as it is
    render();
  },
  note(n) { pane = "notes"; openEditor(n); },
  noteSaved(name) { if (editing) { editing.old = name; if (!editing.name) editing.name = ""; } },
  toast(t) {
    $("toast").replaceChildren(ic("check-circle", "sm"), el("span", "", t));
    $("toast").hidden = false;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => { $("toast").hidden = true; }, 2000);
  },
};
api("hub_ready");
