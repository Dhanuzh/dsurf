// dsurf Tasks: smart lists (Today, Upcoming, All, Overdue, Completed),
// custom lists, tags, priorities, subtasks, repeats, a details pane and a
// week view. Tasks are stored by the browser per profile
// (dsurf-tasks.json); this page reads them through dsurf.hub(data).
"use strict";

const W = new URLSearchParams(location.search).get("w");
const $ = (id) => document.getElementById(id);
const ic = (n, c = "sm") => dsurfIcons.ic(n, c);
const LS = "dsurf.tasks.view";
let H = null;
let saved = {};
try { saved = JSON.parse(localStorage.getItem(LS) || "{}"); } catch {}
let view = saved.view || "list"; // list | week
let scope = saved.scope || "today"; // today|upcoming|all|overdue|done|list:<name>|tag:<t>
let sort = saved.sort || "smart"; // smart|due|priority|manual|created
let compact = !!saved.compact;
let q = "";
let selected = null; // task id (details pane)
let cursor = null; // keyboard cursor
let weekStart = startOfWeek(new Date());
const completing = new Set();

function persist() { localStorage.setItem(LS, JSON.stringify({ view, scope, sort, compact })); }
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
const nowS = () => Math.floor(Date.now() / 1000);
function day0(d) { return new Date(d.getFullYear(), d.getMonth(), d.getDate()); }
function startOfWeek(d) { const x = day0(d); x.setDate(x.getDate() - ((x.getDay() + 6) % 7)); return x; }
function endOfToday() { const d = new Date(); d.setHours(23, 59, 59, 999); return Math.floor(d / 1000); }
function update(t, patch) { Object.assign(t, patch); api("task_update", { id: t.id, patch }); render(); }

// ------------------------------------------------------------ parsing

const PRIO = { high: 3, h: 3, "3": 3, "1": 3, medium: 2, med: 2, m: 2, "2": 2, low: 1, l: 1 };
const REPEAT_LABEL = { daily: "Every day", weekdays: "Every weekday", weekly: "Every week", monthly: "Every month" };
// "Review the PR friday #work !high every week" → text, due, tags, priority, repeat.
function parseQuick(input) {
  let s = " " + input + " ";
  const tags = [];
  s = s.replace(/\s#([\p{L}\p{N}_\-/]+)/gu, (_, t) => { tags.push(t.toLowerCase()); return " "; });
  let priority = 0;
  s = s.replace(/\s!(high|medium|med|low|[hml123])\b/i, (_, p) => { priority = PRIO[p.toLowerCase()] || 0; return " "; });
  s = s.replace(/\s(!!!|!!)(?=\s)/, (_, p) => { priority = p.length === 3 ? 3 : 2; return " "; });
  let repeat = "";
  s = s.replace(/\bevery\s+(day|weekday|week|month)\b|\b(daily|weekly|monthly)\b/i, (m, a, b) => {
    const w = (a || b).toLowerCase();
    repeat = { day: "daily", daily: "daily", weekday: "weekdays", week: "weekly", weekly: "weekly", month: "monthly", monthly: "monthly" }[w];
    return " ";
  });
  // Phrases dsurfWhen does not know.
  s = s.replace(/\b(this\s+)?weekend\b/i, " saturday ").replace(/\bnext\s+week\b/i, " next monday ");
  const r = dsurfWhen.parse(s.trim());
  let due = r.due;
  if (repeat && !due) { const d = new Date(); d.setHours(9, 0, 0, 0); if (d / 1000 <= nowS()) d.setDate(d.getDate() + 1); due = Math.floor(d / 1000); }
  return { text: r.text.trim() || input.trim(), due, tags, priority, repeat };
}
const nextDue = (due, repeat) => dsurfWhen.next(due, repeat);

// ------------------------------------------------------------ scopes

function tasks() { return (H && H.tasks) || []; }
function allLists() {
  const names = new Map(((H && H.lists) || []).map((l) => [l.name, l]));
  for (const t of tasks()) if (t.list && !names.has(t.list)) names.set(t.list, { name: t.list, color: "" });
  return [...names.values()];
}
function allTags() {
  const n = new Map();
  for (const t of tasks()) if (!t.done) for (const g of t.tags || []) n.set(g, (n.get(g) || 0) + 1);
  return [...n.entries()].sort((a, b) => b[1] - a[1]);
}
const SMART = [
  ["today", "Today", "sun", (t) => !t.done && t.due && t.due <= endOfToday()],
  ["upcoming", "Upcoming", "calendar-blank", (t) => !t.done && t.due > endOfToday()],
  ["all", "All open", "tray", (t) => !t.done],
  ["overdue", "Overdue", "warning", (t) => !t.done && t.due && t.due < nowS()],
  ["done", "Completed", "check-circle", (t) => t.done],
];
function scopeFilter(sc = scope) {
  const s = SMART.find((x) => x[0] === sc);
  if (s) return s[3];
  if (sc === "list:") return (t) => !t.done && !t.list;
  if (sc.startsWith("list:")) { const n = sc.slice(5); return (t) => t.list === n && !t.done; }
  if (sc.startsWith("tag:")) { const g = sc.slice(4); return (t) => (t.tags || []).includes(g) && !t.done; }
  return () => true;
}
function scopeName() {
  const s = SMART.find((x) => x[0] === scope);
  if (s) return s[1];
  if (scope === "list:") return "Inbox";
  if (scope.startsWith("list:")) return scope.slice(5);
  if (scope.startsWith("tag:")) return "#" + scope.slice(4);
  return "Tasks";
}
function sorted(list) {
  const by = {
    smart: (a, b) => (a.due || 9e12) - (b.due || 9e12) || b.priority - a.priority || a.id - b.id,
    due: (a, b) => (a.due || 9e12) - (b.due || 9e12),
    priority: (a, b) => b.priority - a.priority || (a.due || 9e12) - (b.due || 9e12),
    manual: (a, b) => (a.order || a.id) - (b.order || b.id),
    created: (a, b) => b.created - a.created,
  }[scope === "done" ? "done" : sort] || ((a, b) => (b.completed || 0) - (a.completed || 0));
  return [...list].sort(by);
}
function visible() {
  const f = scopeFilter();
  const ql = q.toLowerCase();
  return sorted(tasks().filter((t) => f(t) && (!ql
    || t.text.toLowerCase().includes(ql)
    || (t.notes || "").toLowerCase().includes(ql)
    || (t.tags || []).some((g) => g.includes(ql.replace(/^#/, "")))
    || (t.subtasks || []).some((s) => s.text.toLowerCase().includes(ql)))));
}

// ------------------------------------------------------------ navigation

function navItem(id, name, icon, count, color) {
  const b = el("button", "lib-tab");
  b.setAttribute("aria-current", String(scope === id));
  b.setAttribute("aria-selected", String(scope === id));
  const i = el("span", "tic");
  if (color) { i.classList.add("dotc"); i.style.setProperty("--c", color); }
  i.append(ic(icon));
  b.append(i, el("span", "nm", name), el("span", "n", count ? String(count) : ""));
  b.onclick = () => { scope = id; q = ""; cursor = null; persist(); if (view === "week") view = "list"; render(true); };
  // Drop a task on a list or tag to move or tag it.
  if (id.startsWith("list:") || id.startsWith("tag:")) {
    b.ondragover = (e) => { if (dragging) { e.preventDefault(); b.classList.add("drop"); } };
    b.ondragleave = () => b.classList.remove("drop");
    b.ondrop = (e) => {
      e.preventDefault(); b.classList.remove("drop");
      const t = tasks().find((x) => x.id === dragging);
      if (!t) return;
      if (id.startsWith("list:")) update(t, { list: id.slice(5) });
      else if (!(t.tags || []).includes(id.slice(4))) update(t, { tags: [...(t.tags || []), id.slice(4)] });
    };
  }
  return b;
}
function renderNav() {
  const out = [];
  for (const [id, name, icon, f] of SMART) out.push(navItem(id, name, icon, id === "done" ? 0 : tasks().filter(f).length));
  out.push(el("div", "tk-sec", "Lists"));
  out.push(navItem("list:", "Inbox", "tray-arrow-down", tasks().filter((t) => !t.done && !t.list).length));
  for (const l of allLists()) {
    const b = navItem("list:" + l.name, l.name, "list-checks", tasks().filter((t) => !t.done && t.list === l.name).length, l.color);
    b.oncontextmenu = (e) => { e.preventDefault(); listMenu(l, b); };
    out.push(b);
  }
  out.push(btn("New list", newList, "btn ghost small tk-newlist", "plus"));
  const tags = allTags();
  if (tags.length) {
    out.push(el("div", "tk-sec", "Tags"));
    for (const [g, n] of tags.slice(0, 20)) out.push(navItem("tag:" + g, "#" + g, "hash", n));
  }
  out.push(el("span", "grow"));
  const f = el("div", "lib-foot");
  f.append(el("span", "", "Keys: N new · / search · J/K move · X done · Enter details"));
  out.push(f);
  $("nav").replaceChildren(...out);
}
const LIST_COLORS = ["#7c83ff", "#3fc48f", "#f4b544", "#f2706b", "#4fb6e8", "#c77dff", "#9aa0a6"];
function saveLists(lists, extra = {}) { H.lists = lists; api("task_lists_save", { lists, ...extra }); render(); }
function newList() {
  const name = prompt("List name");
  if (!name || !name.trim()) return;
  const lists = allLists().filter((l) => l.name !== name.trim());
  lists.push({ name: name.trim(), color: LIST_COLORS[lists.length % LIST_COLORS.length] });
  scope = "list:" + name.trim();
  persist();
  saveLists(lists);
}
function listMenu(l, anchor) {
  popMenu(anchor, [
    ["Rename…", () => {
      const to = prompt("Rename list", l.name);
      if (!to || !to.trim() || to.trim() === l.name) return;
      for (const t of tasks()) if (t.list === l.name) t.list = to.trim();
      if (scope === "list:" + l.name) { scope = "list:" + to.trim(); persist(); }
      saveLists(allLists().map((x) => (x.name === l.name ? { ...x, name: to.trim() } : x)), { rename_from: l.name, rename_to: to.trim() });
    }],
    ["Colour", () => {
      const i = LIST_COLORS.indexOf(l.color);
      saveLists(allLists().map((x) => (x.name === l.name ? { ...x, color: LIST_COLORS[(i + 1) % LIST_COLORS.length] } : x)));
    }],
    ["Delete list (tasks move to Inbox)", () => {
      if (!confirm(`Delete the list “${l.name}”? Its tasks move to the Inbox.`)) return;
      for (const t of tasks()) if (t.list === l.name) t.list = "";
      if (scope === "list:" + l.name) { scope = "list:"; persist(); }
      saveLists(allLists().filter((x) => x.name !== l.name), { rename_from: l.name, rename_to: "" });
    }],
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

// ------------------------------------------------------------ list view

function quickAdd() {
  const form = el("form", "tk-add");
  const plus = el("span", "tk-add-ic");
  plus.append(ic("plus"));
  const input = el("input", "input");
  input.id = "quick";
  input.placeholder = "Add a task: “Review the PR friday 3pm #work !high every week”";
  input.setAttribute("aria-label", "New task");
  const chips = el("div", "tk-chips");
  input.oninput = () => {
    const p = parseQuick(input.value);
    chips.replaceChildren();
    if (!input.value.trim()) return;
    if (p.due) chips.append(chip("calendar-blank", dsurfWhen.label(p.due)));
    if (p.repeat) chips.append(chip("arrows-clockwise", REPEAT_LABEL[p.repeat]));
    if (p.priority) chips.append(chip("flag", ["", "Low", "Medium", "High"][p.priority], "p" + p.priority));
    for (const g of p.tags) chips.append(chip("hash", g));
    const l = listOfScope();
    if (l) chips.append(chip("list-checks", l));
  };
  form.onsubmit = (e) => {
    e.preventDefault();
    if (!input.value.trim()) return;
    const p = parseQuick(input.value);
    const extra = { tags: p.tags, priority: p.priority, repeat: p.repeat };
    const l = listOfScope();
    if (l) extra.list = l;
    if (scope.startsWith("tag:") && !p.tags.includes(scope.slice(4))) extra.tags.push(scope.slice(4));
    let due = p.due;
    if (!due && scope === "today") { const d = new Date(); d.setHours(18, 0, 0, 0); due = Math.floor(d / 1000); }
    api("task_add", { text: p.text, due, extra });
    input.value = "";
    chips.replaceChildren();
  };
  form.append(plus, input);
  return [form, chips];
}
function listOfScope() { return scope.startsWith("list:") && scope.length > 5 ? scope.slice(5) : ""; }
function chip(icon, text, cls = "") { const c = el("span", "tk-chip " + cls); c.append(ic(icon), text); return c; }

let dragging = null;
function row(t) {
  const late = !t.done && t.due && t.due < nowS();
  const r = el("div", `tk-row${t.done ? " done" : ""}${late ? " late" : ""}${selected === t.id ? " sel" : ""}${cursor === t.id ? " cur" : ""}${completing.has(t.id) ? " completing" : ""}`);
  r.dataset.id = t.id;
  r.tabIndex = -1;
  const box = el("button", `tk-check p${t.priority || 0}`);
  box.setAttribute("role", "checkbox");
  box.setAttribute("aria-checked", String(!!t.done));
  box.setAttribute("aria-label", t.done ? "Mark as not done" : "Mark as done");
  box.append(ic("check"));
  box.onclick = (e) => { e.stopPropagation(); toggle(t); };
  const body = el("div", "tk-body");
  body.append(el("div", "tk-text", t.text));
  const meta = el("div", "tk-meta");
  if (t.due) { const d = el("span", late ? "late" : ""); d.append(ic("calendar-blank"), dsurfWhen.label(t.due)); meta.append(d); }
  if (t.repeat) { const d = el("span"); d.append(ic("arrows-clockwise")); d.title = REPEAT_LABEL[t.repeat]; meta.append(d); }
  const subs = t.subtasks || [];
  if (subs.length) { const d = el("span"); d.append(ic("list-checks"), `${subs.filter((s) => s.done).length}/${subs.length}`); meta.append(d); }
  if (t.notes) { const d = el("span"); d.append(ic("note")); d.title = "Has notes"; meta.append(d); }
  if (t.url) { const d = el("span", "tk-link"); d.append(ic("link-simple"), t.url.startsWith("work:") ? "Work" : t.url.replace(/^https?:\/\/(www\.)?/, "").split("/")[0]); meta.append(d); }
  if (t.list && !scope.startsWith("list:")) { const d = el("span"); d.append(ic("list-checks"), t.list); meta.append(d); }
  for (const g of t.tags || []) meta.append(el("span", "tk-tag", "#" + g));
  if (meta.childNodes.length) body.append(meta);
  r.append(box, body);
  if (t.priority) { const f = el("span", `tk-flag p${t.priority}`); f.append(ic("flag")); f.title = ["", "Low", "Medium", "High"][t.priority] + " priority"; r.append(f); }
  r.onclick = () => { selected = t.id; cursor = t.id; render(); };
  r.draggable = !t.done;
  r.ondragstart = (e) => { dragging = t.id; e.dataTransfer.effectAllowed = "move"; r.classList.add("dragging"); };
  r.ondragend = () => { dragging = null; r.classList.remove("dragging"); document.querySelectorAll(".drop").forEach((x) => x.classList.remove("drop")); };
  r.ondragover = (e) => { if (dragging && dragging !== t.id && sort === "manual") { e.preventDefault(); r.classList.add("drop"); } };
  r.ondragleave = () => r.classList.remove("drop");
  r.ondrop = (e) => {
    e.preventDefault();
    r.classList.remove("drop");
    if (sort !== "manual") return;
    const list = visible();
    const moving = tasks().find((x) => x.id === dragging);
    const i = list.findIndex((x) => x.id === t.id);
    if (!moving || i < 0) return;
    // Place before the drop target: halfway between it and the one above.
    const above = list[i - 1] && list[i - 1].id !== moving.id ? list[i - 1] : null;
    const o = (x) => x.order || x.id;
    update(moving, { order: above ? (o(above) + o(t)) / 2 : o(t) - 1 });
  };
  return r;
}
function toggle(t) {
  if (!t.done && !completing.has(t.id)) {
    completing.add(t.id);
    render();
    setTimeout(() => {
      completing.delete(t.id);
      const next = t.repeat ? nextDue(t.due, t.repeat) : undefined;
      if (t.repeat) { t.due = next; } else { t.done = true; t.completed = nowS(); }
      api("task_toggle", { id: t.id, next_due: next });
      toast(t.repeat ? `Done. Next: ${dsurfWhen.label(next)}` : "Done");
      render();
    }, 380);
    return;
  }
  t.done = false;
  api("task_toggle", { id: t.id });
  render();
}
function listView() {
  const head = el("div", "lib-head");
  head.append(el("h1", "", scopeName()));
  const search = el("input", "input");
  search.type = "search";
  search.id = "search";
  search.placeholder = "Search tasks";
  search.value = q;
  search.style.width = "180px";
  search.oninput = () => { q = search.value; render(); };
  const sel = el("select", "input tk-sort");
  sel.setAttribute("aria-label", "Sort");
  for (const [v, label] of [["smart", "Smart order"], ["due", "Due date"], ["priority", "Priority"], ["manual", "My order (drag)"], ["created", "Newest first"]]) {
    const o = el("option", "", label); o.value = v; if (v === sort) o.selected = true; sel.append(o);
  }
  sel.onchange = () => { sort = sel.value; persist(); render(); };
  head.append(search);
  if (scope !== "done") head.append(sel);
  else if (visible().length) head.append(btn("Clear completed", () => { if (confirm("Delete all completed tasks?")) api("tasks_clear_done"); }, "btn small", "broom"));
  const out = [head];
  if (scope !== "done") out.push(...quickAdd());
  const list = visible();
  if (!list.length) {
    const e = el("div", "tk-empty");
    e.append(ic(scope === "done" ? "check-circle" : "sun-horizon", "xl"),
      el("div", "", q ? "No tasks match." : scope === "today" ? "Nothing due today." : scope === "done" ? "No completed tasks yet." : "No tasks here."),
      el("div", "muted", q ? "" : "Write tasks the way you would say them; dates, #tags, !priority and “every week” are understood."));
    out.push(e);
    return out;
  }
  if (scope === "today" || scope === "all") {
    // Group: overdue first, then the rest.
    const late = list.filter((t) => t.due && t.due < day0(new Date()) / 1000);
    const rest = list.filter((t) => !late.includes(t));
    if (late.length) out.push(groupHead("Overdue", late.length, "late"), group(late));
    if (rest.length) out.push(...(late.length ? [groupHead(scope === "today" ? "Today" : "Open", rest.length)] : []), group(rest));
  } else if (scope === "upcoming") {
    let lastDay = "", g = null;
    for (const t of list) {
      const d = new Date(t.due * 1000);
      const k = d.toDateString();
      if (k !== lastDay) {
        lastDay = k;
        out.push(groupHead(d.toLocaleDateString(undefined, { weekday: "long", month: "short", day: "numeric" }), list.filter((x) => new Date(x.due * 1000).toDateString() === k).length));
        g = el("div", "tk-list"); out.push(g);
      }
      g.append(row(t));
    }
  } else {
    out.push(group(list));
  }
  return out;
}
function groupHead(name, n, cls = "") { const h = el("div", "day " + cls); h.append(el("span", "", name), el("span", "tk-n", String(n))); return h; }
function group(list) { const g = el("div", "tk-list"); for (const t of list) g.append(row(t)); return g; }

// ------------------------------------------------------------ week view

function weekView() {
  const head = el("div", "lib-head");
  const end = new Date(weekStart); end.setDate(end.getDate() + 6);
  head.append(el("h1", "", `${weekStart.toLocaleDateString(undefined, { month: "short", day: "numeric" })} – ${end.toLocaleDateString(undefined, { month: "short", day: "numeric" })}`),
    btn("", () => { weekStart.setDate(weekStart.getDate() - 7); render(); }, "icon-btn", "caret-left", "Previous week"),
    btn("This week", () => { weekStart = startOfWeek(new Date()); render(); }, "btn small"),
    btn("", () => { weekStart.setDate(weekStart.getDate() + 7); render(); }, "icon-btn", "caret-right", "Next week"));
  const grid = el("div", "tk-week");
  const today = day0(new Date()).getTime();
  for (let i = 0; i < 7; i++) {
    const d = new Date(weekStart); d.setDate(d.getDate() + i);
    const from = d.getTime() / 1000, to = from + 86400;
    const col = el("div", "tk-day" + (d.getTime() === today ? " today" : "") + (d.getTime() < today ? " past" : ""));
    const h = el("div", "tk-dayh");
    h.append(el("span", "wd", d.toLocaleDateString(undefined, { weekday: "short" })), el("span", "dn", String(d.getDate())));
    col.append(h);
    const items = sorted(tasks().filter((t) => t.due >= from && t.due < to && (!t.done || t.completed)));
    for (const t of items) {
      const c = el("div", `tk-card p${t.priority || 0}${t.done ? " done" : ""}`);
      const box = el("button", `tk-check p${t.priority || 0}`);
      box.setAttribute("role", "checkbox");
      box.setAttribute("aria-checked", String(!!t.done));
      box.setAttribute("aria-label", "Done");
      box.append(ic("check"));
      box.onclick = (e) => { e.stopPropagation(); toggle(t); };
      const tt = el("div", "tt", t.text);
      const time = new Date(t.due * 1000);
      c.append(box, tt);
      if (!(time.getHours() === 9 && time.getMinutes() === 0)) c.append(el("span", "tm", time.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" })));
      c.draggable = !t.done;
      c.ondragstart = () => { dragging = t.id; };
      c.ondragend = () => { dragging = null; };
      c.onclick = () => { selected = t.id; render(); };
      col.append(c);
    }
    // Drop a task on a day to move it there (same time of day).
    col.ondragover = (e) => { if (dragging) { e.preventDefault(); col.classList.add("drop"); } };
    col.ondragleave = () => col.classList.remove("drop");
    col.ondrop = (e) => {
      e.preventDefault(); col.classList.remove("drop");
      const t = tasks().find((x) => x.id === dragging);
      if (!t) return;
      const old = new Date((t.due || 0) * 1000);
      const nd = new Date(d); nd.setHours(t.due ? old.getHours() : 9, t.due ? old.getMinutes() : 0, 0, 0);
      update(t, { due: Math.floor(nd / 1000) });
    };
    const add = el("input", "tk-dayadd");
    add.placeholder = "+ Add";
    add.setAttribute("aria-label", `Add a task on ${d.toDateString()}`);
    add.onkeydown = (e) => {
      if (e.key !== "Enter" || !add.value.trim()) return;
      const p = parseQuick(add.value);
      const nd = new Date(d);
      if (p.due) { const pd = new Date(p.due * 1000); nd.setHours(pd.getHours(), pd.getMinutes(), 0, 0); } else nd.setHours(9, 0, 0, 0);
      api("task_add", { text: p.text, due: Math.floor(nd / 1000), extra: { tags: p.tags, priority: p.priority, repeat: p.repeat } });
      add.value = "";
    };
    col.append(add);
    grid.append(col);
  }
  const undated = tasks().filter((t) => !t.done && !t.due);
  const out = [head, grid];
  if (undated.length) {
    out.push(groupHead("No date: drag onto a day", undated.length));
    const box = el("div", "tk-undated");
    for (const t of sorted(undated).slice(0, 40)) {
      const c = el("div", "tk-pill", t.text);
      c.draggable = true;
      c.ondragstart = () => { dragging = t.id; };
      c.ondragend = () => { dragging = null; };
      c.onclick = () => { selected = t.id; render(); };
      box.append(c);
    }
    out.push(box);
  }
  return out;
}

// ------------------------------------------------------------ details

function toLocalInput(secs) {
  if (!secs) return "";
  const d = new Date(secs * 1000);
  const p = (n) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}T${p(d.getHours())}:${p(d.getMinutes())}`;
}
function field(label, ctl) { const f = el("label", "tk-field"); f.append(el("span", "fl", label), ctl); return f; }
let notesTimer = null;
function renderDetail() {
  const pane = $("detail");
  const t = tasks().find((x) => x.id === selected);
  if (!t) { pane.hidden = true; return; }
  // Do not rebuild while the user is typing in the pane.
  if (pane.contains(document.activeElement) && document.activeElement.matches("input:not([type=checkbox]), textarea") && pane.dataset.id === String(t.id)) return;
  pane.hidden = false;
  pane.dataset.id = t.id;
  const top = el("div", "tk-dtop");
  const box = el("button", `tk-check p${t.priority || 0}`);
  box.setAttribute("role", "checkbox");
  box.setAttribute("aria-checked", String(!!t.done));
  box.setAttribute("aria-label", "Done");
  box.append(ic("check"));
  box.onclick = () => toggle(t);
  const title = el("textarea", "tk-title");
  title.rows = 1;
  title.value = t.text;
  title.setAttribute("aria-label", "Task");
  title.onchange = () => { if (title.value.trim()) update(t, { text: title.value.trim() }); };
  title.onkeydown = (e) => { if (e.key === "Enter") { e.preventDefault(); title.blur(); } };
  top.append(box, title, btn("", () => { selected = null; render(); }, "icon-btn", "x", "Close details"));
  const due = el("input", "input");
  due.type = "datetime-local";
  due.value = toLocalInput(t.due);
  due.onchange = () => update(t, { due: due.value ? Math.floor(new Date(due.value) / 1000) : 0 });
  const dueRow = el("div", "tk-inline");
  dueRow.append(due);
  for (const [label, add] of [["Today", 0], ["Tomorrow", 1], ["Next week", 7]]) {
    dueRow.append(btn(label, () => { const d = new Date(); d.setDate(d.getDate() + add); d.setHours(add === 0 ? 18 : 9, 0, 0, 0); update(t, { due: Math.floor(d / 1000) }); }, "btn ghost small"));
  }
  if (t.due) dueRow.append(btn("", () => update(t, { due: 0 }), "icon-btn", "x", "Remove date"));
  const rep = el("select", "input");
  for (const [v, label] of [["", "Does not repeat"], ["daily", "Every day"], ["weekdays", "Every weekday"], ["weekly", "Every week"], ["monthly", "Every month"]]) {
    const o = el("option", "", label); o.value = v; if ((t.repeat || "") === v) o.selected = true; rep.append(o);
  }
  rep.onchange = () => update(t, { repeat: rep.value });
  const prio = el("div", "seg");
  for (const [v, label] of [[0, "None"], [1, "Low"], [2, "Medium"], [3, "High"]]) {
    const b = el("button", "", label);
    b.setAttribute("aria-pressed", String((t.priority || 0) === v));
    b.onclick = () => update(t, { priority: v });
    prio.append(b);
  }
  const list = el("select", "input");
  for (const l of [{ name: "" }, ...allLists()]) { const o = el("option", "", l.name || "Inbox"); o.value = l.name; if ((t.list || "") === l.name) o.selected = true; list.append(o); }
  list.onchange = () => update(t, { list: list.value });
  const tags = el("div", "tk-tags");
  for (const g of t.tags || []) {
    const c = el("span", "tk-tag removable", "#" + g);
    const x = btn("", () => update(t, { tags: t.tags.filter((y) => y !== g) }), "tk-x", "x", `Remove ${g}`);
    c.append(x);
    tags.append(c);
  }
  const addTag = el("input", "tk-tagadd");
  addTag.placeholder = "Add tag";
  addTag.setAttribute("aria-label", "Add tag");
  addTag.onkeydown = (e) => {
    if ((e.key === "Enter" || e.key === ",") && addTag.value.trim()) {
      e.preventDefault();
      update(t, { tags: [...(t.tags || []), addTag.value.trim().replace(/^#/, "").toLowerCase()] });
      setTimeout(() => $("detail").querySelector(".tk-tagadd")?.focus(), 0);
    }
  };
  tags.append(addTag);
  // Subtasks
  const subs = el("div", "tk-subs");
  const st = t.subtasks || [];
  for (const s of st) {
    const r = el("div", "tk-sub" + (s.done ? " done" : ""));
    const cb = el("input");
    cb.type = "checkbox";
    cb.checked = s.done;
    cb.setAttribute("aria-label", s.text);
    cb.onchange = () => update(t, { subtasks: st.map((x) => (x.id === s.id ? { ...x, done: cb.checked } : x)) });
    const tx = el("input", "tk-subtext");
    tx.value = s.text;
    tx.onchange = () => update(t, { subtasks: tx.value.trim() ? st.map((x) => (x.id === s.id ? { ...x, text: tx.value } : x)) : st.filter((x) => x.id !== s.id) });
    r.append(cb, tx, btn("", () => update(t, { subtasks: st.filter((x) => x.id !== s.id) }), "icon-btn tk-subx", "x", "Delete step"));
    subs.append(r);
  }
  const addSub = el("input", "tk-subadd");
  addSub.placeholder = "+ Add a step";
  addSub.setAttribute("aria-label", "Add a step");
  addSub.onkeydown = (e) => {
    if (e.key !== "Enter" || !addSub.value.trim()) return;
    update(t, { subtasks: [...st, { id: Date.now(), text: addSub.value.trim(), done: false }] });
    setTimeout(() => $("detail").querySelector(".tk-subadd")?.focus(), 0);
  };
  subs.append(addSub);
  const notes = el("textarea", "input tk-notes");
  notes.value = t.notes || "";
  notes.placeholder = "Notes (Markdown)";
  notes.oninput = () => { clearTimeout(notesTimer); t.notes = notes.value; notesTimer = setTimeout(() => api("task_update", { id: t.id, patch: { notes: notes.value } }), 600); };
  const link = el("div", "tk-inline");
  if (t.url) {
    const a = el("a", "tk-url", t.url.startsWith("work:") ? "Work canvas" : t.url);
    a.href = "#";
    a.onclick = (e) => { e.preventDefault(); t.url.startsWith("work:") ? (api("open_work"), api("work_select", { work: Number(t.url.slice(5)) })) : api("open_url", { url: t.url, new_tab: true }); };
    link.append(ic("link-simple"), a, btn("", () => update(t, { url: "" }), "icon-btn", "x", "Remove link"));
  }
  const hist = el("div", "tk-hist");
  for (const [at, what] of [...(t.history || [])].reverse().slice(0, 8)) hist.append(el("div", "", `${what} · ${new Date(at * 1000).toLocaleString(undefined, { month: "short", day: "numeric", hour: "numeric", minute: "2-digit" })}`));
  const del = btn("Delete task", () => { api("task_delete", { id: t.id }); selected = null; toast("Task deleted"); }, "btn danger small", "trash");
  pane.replaceChildren(top,
    field("Due", dueRow), field("Repeat", rep), field("Priority", prio), field("List", list), field("Tags", tags),
    field("Steps", subs), field("Notes", notes), ...(t.url ? [field("Link", link)] : []),
    ...(hist.childNodes.length ? [field("History", hist)] : []), del);
  requestAnimationFrame(() => { title.style.height = "auto"; title.style.height = title.scrollHeight + "px"; });
}

// ------------------------------------------------------------ render

function render(switched) {
  if (!H) return;
  for (const b of $("views").children) b.setAttribute("aria-pressed", String(b.dataset.v === view));
  $("density").classList.toggle("on", compact);
  document.body.classList.toggle("tk-compact", compact);
  renderNav();
  const v = view === "week" ? weekView() : listView();
  if (switched) { const i = $("inner"); i.classList.remove("anim-rise"); void i.offsetWidth; i.classList.add("anim-rise"); }
  const a = document.activeElement;
  const keep = a && a.id && (a.id === "quick" || a.id === "search") ? a.id : null;
  const pos = keep ? a.selectionStart : 0;
  const val = keep === "quick" ? a.value : null;
  $("inner").replaceChildren(...v);
  if (keep) { const n = $(keep); if (n) { if (val !== null) { n.value = val; n.dispatchEvent(new Event("input")); } n.focus(); n.setSelectionRange(pos, pos); } }
  renderDetail();
}

let toastTimer = null;
function toast(t) {
  $("toast").replaceChildren(ic("check-circle"), el("span", "", t));
  $("toast").hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { $("toast").hidden = true; }, 2200);
}

for (const b of $("views").children) b.onclick = () => { view = b.dataset.v; persist(); render(true); };
$("density").onclick = () => { compact = !compact; persist(); render(); };
$("close").onclick = () => dsurfClosePage(api);
document.addEventListener("keydown", (e) => {
  const typing = e.target.matches("input, textarea, select");
  if (e.key === "Escape") {
    if (typing) { e.target.blur(); return; }
    if (selected) { selected = null; render(); return; }
    dsurfClosePage(api, true);
    return;
  }
  if (typing || e.ctrlKey || e.metaKey || e.altKey) return;
  const list = view === "list" ? visible() : [];
  const i = list.findIndex((t) => t.id === cursor);
  const t = list[i];
  const k = e.key.toLowerCase();
  if (k === "n") { e.preventDefault(); if (view !== "list") { view = "list"; render(); } $("quick")?.focus(); }
  else if (e.key === "/") { e.preventDefault(); $("search")?.focus(); }
  else if (k === "j" || e.key === "ArrowDown") { e.preventDefault(); cursor = (list[Math.min(list.length - 1, i + 1)] || {}).id ?? null; render(); document.querySelector(".tk-row.cur")?.scrollIntoView({ block: "nearest" }); }
  else if (k === "k" || e.key === "ArrowUp") { e.preventDefault(); cursor = (list[Math.max(0, i - 1)] || {}).id ?? null; render(); document.querySelector(".tk-row.cur")?.scrollIntoView({ block: "nearest" }); }
  else if ((k === "x" || e.key === " ") && t) { e.preventDefault(); toggle(t); }
  else if (e.key === "Enter" && t) { selected = t.id; render(); }
  else if ((e.key === "Delete" || e.key === "Backspace") && t) { api("task_delete", { id: t.id }); toast("Task deleted"); }
  else if (["0", "1", "2", "3"].includes(e.key) && t) update(t, { priority: Number(e.key) });
  else if (k === "w") { view = "week"; persist(); render(true); }
  else if (k === "l") { view = "list"; persist(); render(true); }
});

window.dsurf = {
  update(state) { dsurfTheme.apply(state); },
  hub(data) { H = data; render(); },
  toast,
};
setInterval(() => { if (!document.activeElement.matches("input, textarea")) render(); }, 60000);
api("tasks_ready");
