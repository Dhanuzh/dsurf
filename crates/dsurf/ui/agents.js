// dsurf Agent Center: start agent tasks, watch the running ones (pause,
// resume, stop, approve), and review finished runs, schedules and every
// page action agents took. Running tasks, schedules and the panel's run come
// with the browser state (dsurf.update); finished runs, the action log and
// the model come from dsurf.agents.
"use strict";

const W = new URLSearchParams(location.search).get("w");
const $ = (id) => document.getElementById(id);
let S = null; // browser state
let A = null; // agent center data
let tab = "overview";
let filter = "all";
let q = "";
const open = new Set(); // expanded task ids
let draft = { goal: "", url: "", type: "general" };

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
const ic = (n, c = "sm") => dsurfIcons.ic(n, c);
function btn(label, fn, cls = "btn small", icon, title) {
  const b = el("button", cls);
  if (icon) b.append(ic(icon));
  if (label) b.append(label);
  if (title) { b.title = title; b.setAttribute("aria-label", title); }
  b.onclick = (e) => { e.stopPropagation(); fn(e); };
  return b;
}
function host(url) { try { return new URL(url).hostname.replace(/^www\./, ""); } catch { return ""; } }
function ago(secs) {
  const now = Date.now() / 1000;
  const d = Math.max(0, now - secs);
  if (d < 60) return "just now";
  if (d < 3600) return `${Math.floor(d / 60)} min ago`;
  if (d < 86400) return `${Math.floor(d / 3600)} h ago`;
  return new Date(secs * 1000).toLocaleDateString(undefined, { month: "short", day: "numeric" });
}
function dur(a, b) {
  const s = Math.max(0, Math.round((b || Date.now() / 1000) - a));
  if (s < 60) return `${s}s`;
  if (s < 3600) return `${Math.floor(s / 60)}m ${s % 60}s`;
  return `${Math.floor(s / 3600)}h ${Math.floor((s % 3600) / 60)}m`;
}

// Agent types: one agent, different instructions. The prefix is part of the
// goal the model sees, so a run can be retried exactly as it was.
const TYPES = [
  ["general", "General", "sparkle", "", "What should the agent do?"],
  ["browse", "Browser", "cursor-click", "Use the browser to do this: ", "Sign up for the newsletter on this site"],
  ["research", "Research", "flask", "Research this across several reliable sources. Open the relevant pages, then answer with the key findings and the URLs you used. Topic: ", "The best Rust crates for browser automation"],
  ["extract", "Extract", "database", "Extract the requested information from the page as a Markdown table, using only data shown on the page. Request: ", "All plan names, prices and limits"],
  ["compare", "Compare", "scales", "Compare the following. Look at each one, then answer with a Markdown comparison table and a short recommendation. Compare: ", "Tauri, Electron and Wails for desktop apps"],
  ["write", "Writing", "pen-nib", "Collect what you need from the page, then write the following: ", "A short summary of this article for my team"],
];
function typeOf(goal) {
  for (const t of TYPES) if (t[3] && goal.startsWith(t[3])) return [t, goal.slice(t[3].length)];
  return [TYPES[0], goal];
}
const KIND = { task: ["Task", "robot"], schedule: ["Scheduled", "timer"], work: ["Work canvas", "briefcase"] };
const STATUS = {
  running: ["Running", "spinner-gap", "run"],
  paused: ["Paused", "pause", "pause"],
  approval: ["Needs your OK", "hand-palm", "warn"],
  done: ["Done", "check-circle", "ok"],
  failed: ["Failed", "x-circle", "bad"],
  stopped: ["Stopped", "stop", "muted"],
};
function statusOf(t) {
  if (t.approval) return "approval";
  if (t.status === "running" && t.paused) return "paused";
  return t.status;
}
function badge(st) {
  const [label, icon, cls] = STATUS[st] || [st, "info", "muted"];
  const b = el("span", `ag-status ${cls}`);
  b.append(ic(icon), label);
  return b;
}

// ------------------------------------------------------------- data views

function live() { return (S && S.tasks) || []; }
function running() { return live().filter((t) => t.status === "running"); }
function history() {
  // Finished runs: saved history, plus finished live ones not saved yet.
  const saved = (A && A.history) || [];
  const ids = new Set(saved.map((t) => t.id));
  const fresh = live().filter((t) => t.status !== "running" && !ids.has(t.id));
  return [...fresh, ...saved];
}

const TABS = [
  ["overview", "squares-four", "Overview", () => running().length + (S?.agent?.running ? 1 : 0)],
  ["history", "clock-counter-clockwise", "History", () => history().length],
  ["schedules", "timer", "Schedules", () => (S?.schedules || []).length],
  ["activity", "list-checks", "Activity log", () => (A?.log || []).length],
];

function renderTabs() {
  $("tabs").replaceChildren(...TABS.map(([id, icon, name, n]) => {
    const b = el("button", "lib-tab");
    b.setAttribute("role", "tab");
    b.setAttribute("aria-selected", String(id === tab));
    const i = el("span", "tic");
    i.append(ic(icon));
    const c = n();
    b.append(i, el("span", "", name), el("span", "n", c ? String(c) : ""));
    b.onclick = () => { if (tab !== id) { tab = id; q = ""; render(true); } };
    return b;
  }), el("span", "grow"), foot());
}
function foot() {
  const f = el("div", "lib-foot");
  f.append(el("span", "", "Agents never see private windows. Sensitive steps wait for your OK."));
  return f;
}

function renderModel() {
  const m = $("model");
  const a = A?.agent;
  m.replaceChildren();
  if (!a) return;
  const dot = el("span", `dot ${a.ready ? "ok" : "bad"}`);
  m.append(dot, el("span", "", a.ready ? a.model : "Set up a model"));
  m.onclick = () => api("open_settings", { pane: "agent" });
}

// ------------------------------------------------------------- overview

function composer() {
  const card = el("div", "ag-new");
  const types = el("div", "ag-types");
  types.setAttribute("role", "radiogroup");
  types.setAttribute("aria-label", "Agent type");
  for (const [id, name, icon] of TYPES) {
    const b = el("button", "ag-type");
    b.setAttribute("role", "radio");
    b.setAttribute("aria-checked", String(draft.type === id));
    b.append(ic(icon), name);
    b.onclick = () => { draft.type = id; render(); setTimeout(() => card.querySelector("textarea")?.focus(), 0); };
    types.append(b);
  }
  const t = TYPES.find((x) => x[0] === draft.type) || TYPES[0];
  const goal = el("textarea", "input ag-goal");
  goal.rows = 2;
  goal.placeholder = t[4];
  goal.value = draft.goal;
  goal.setAttribute("aria-label", "Goal");
  goal.oninput = () => { draft.goal = goal.value; run.disabled = !goal.value.trim() || !A?.agent?.ready; };
  const url = el("input", "input ag-url");
  url.placeholder = "Start page (optional): a URL or search";
  url.value = draft.url;
  url.setAttribute("aria-label", "Start page");
  url.oninput = () => { draft.url = url.value; };
  const run = btn("Run in background", start, "btn primary", "play");
  run.disabled = !draft.goal.trim() || !A?.agent?.ready;
  const sched = btn("Schedule…", (e) => scheduleMenu(e.currentTarget), "btn", "timer");
  sched.disabled = run.disabled;
  goal.addEventListener("input", () => { sched.disabled = run.disabled; });
  goal.onkeydown = (e) => { if (e.key === "Enter" && (e.ctrlKey || e.metaKey) && !run.disabled) start(); };
  const row = el("div", "ag-row");
  row.append(url, sched, run);
  card.append(types, goal, row);
  if (A && !A.agent.ready) {
    const w = el("div", "ag-note");
    w.append(ic("info"), el("span", "", "Agents need a model. Add a Claude API key or connect dcode-ai in Settings › AI Agent. "),
      btn("Open settings", () => api("open_settings", { pane: "agent" }), "btn ghost small"));
    card.append(w);
  }
  return card;
}
function fullGoal() {
  const t = TYPES.find((x) => x[0] === draft.type) || TYPES[0];
  return t[3] + draft.goal.trim();
}
function start() {
  if (!draft.goal.trim()) return;
  api("agent_run", { text: fullGoal(), background: true, url: draft.url.trim(), agent_type: draft.type });
  draft.goal = "";
  toast("Agent started");
  render();
}
function scheduleMenu(anchor) {
  const old = document.querySelector(".menu-pop");
  if (old) { old.remove(); return; }
  const m = el("div", "menu-pop");
  for (const [label, min] of [["Every hour", 60], ["Every 6 hours", 360], ["Every day", 1440], ["Every week", 10080]]) {
    const b = el("button", "", label);
    b.onclick = () => {
      api("schedule_add", { text: fullGoal(), every_minutes: min, url: draft.url.trim() });
      draft.goal = "";
      m.remove();
      tab = "schedules";
      render(true);
    };
    m.append(b);
  }
  const r = anchor.getBoundingClientRect();
  m.style.top = `${r.bottom + 4}px`;
  m.style.left = `${Math.max(8, r.right - 180)}px`;
  document.body.append(m);
  setTimeout(() => document.addEventListener("click", () => m.remove(), { once: true }), 0);
}

function taskCard(t, liveTask) {
  const st = statusOf(t);
  const [type, goal] = typeOf(t.goal);
  const card = el("div", `ag-card ${st}`);
  const head = el("div", "ag-head");
  const ti = el("span", "ag-ic");
  ti.append(ic(type[2]));
  const txt = el("div", "ag-txt");
  txt.append(el("div", "ag-goal-t", goal));
  const meta = el("div", "ag-meta");
  const kind = KIND[t.kind] || KIND.task;
  meta.append(badge(st));
  meta.append(el("span", "", type[0] === "general" ? kind[0] : `${type[1]} · ${kind[0]}`));
  if (t.url && host(t.url)) meta.append(el("span", "", host(t.url)));
  if (t.model) meta.append(el("span", "", t.model));
  if (t.started) meta.append(el("span", "ag-time", t.status === "running" ? dur(t.started) : `${ago(t.finished || t.started)} · took ${dur(t.started, t.finished)}`));
  txt.append(meta);
  head.append(ti, txt);
  const acts = el("div", "ag-acts");
  if (liveTask && t.status === "running") {
    acts.append(t.paused
      ? btn("Resume", () => api("task_resume", { task: t.id }), "btn small", "play")
      : btn("Pause", () => api("task_pause", { task: t.id }), "btn small", "pause"));
    acts.append(btn("", () => api("task_open", { task: t.id }), "icon-btn", "arrow-square-out", "Show its tab"));
    acts.append(btn("", () => api("task_stop", { task: t.id }), "icon-btn danger", "stop", "Stop"));
  } else {
    acts.append(btn("", () => api("task_retry", { task: t.id }), "icon-btn", "arrow-clockwise", "Run again"));
    if (t.answer) acts.append(btn("", () => saveNote(t), "icon-btn", "note-pencil", "Save answer as a note"));
    acts.append(btn("", () => liveTask ? api("task_dismiss", { task: t.id }) : api("task_history_remove", { task: t.id }), "icon-btn", "x", liveTask ? "Dismiss" : "Remove from history"));
  }
  head.append(acts);
  card.append(head);
  if (t.approval) {
    const ap = el("div", "ag-approval");
    ap.append(ic("hand-palm"), el("span", "", t.approval),
      btn("Allow", () => api("task_approve", { task: t.id, allow: true }), "btn primary small"),
      ...(t.approval_always ? [btn("Always allow", () => api("task_approve", { task: t.id, allow: true, always: true }), "btn small")] : []),
      btn("Deny", () => api("task_approve", { task: t.id, allow: false }), "btn small"));
    card.append(ap);
  }
  const steps = t.steps || [];
  if (t.status === "running" && steps.length) {
    const now = el("div", "ag-now");
    now.append(el("span", "ag-pulse"), el("span", "", steps[steps.length - 1]));
    card.append(now);
  }
  const expanded = open.has(t.id);
  if (t.answer && t.status !== "running") {
    const ans = el("div", "ag-answer md");
    ans.append(window.dsurfMarkdown ? dsurfMarkdown(t.answer, (u) => api("open_url", { url: u, new_tab: true })) : el("div", "", t.answer));
    if (!expanded) ans.classList.add("clip");
    card.append(ans);
  }
  if (steps.length) {
    const tog = btn(expanded ? "Hide steps" : `${steps.length} step${steps.length > 1 ? "s" : ""}`, () => {
      if (open.has(t.id)) open.delete(t.id); else open.add(t.id);
      render();
    }, "btn ghost small ag-more", expanded ? "caret-up" : "caret-down");
    card.append(tog);
    if (expanded) {
      const ol = el("ol", "ag-steps");
      for (const s of steps) ol.append(el("li", "", s));
      card.append(ol);
    }
  }
  return card;
}
function saveNote(t) {
  const [, goal] = typeOf(t.goal);
  const text = `# ${goal.slice(0, 80)}\n\n${t.answer}\n\n---\nAgent run ${new Date((t.finished || t.started) * 1000).toLocaleString()}${t.url ? ` · started on ${t.url}` : ""}\n`;
  api("note_save", { name: "Untitled", text });
  toast("Saved to Notes");
}

function panelCard() {
  const a = S?.agent;
  if (!a?.running) return null;
  const card = el("div", `ag-card ${a.paused ? "paused" : "running"}`);
  const head = el("div", "ag-head");
  const ti = el("span", "ag-ic");
  ti.append(ic("chats"));
  const txt = el("div", "ag-txt");
  txt.append(el("div", "ag-goal-t", "Assistant panel"));
  const meta = el("div", "ag-meta");
  meta.append(badge(a.awaiting_approval ? "approval" : a.paused ? "paused" : "running"), el("span", "", "Working on the current tab"));
  txt.append(meta);
  const acts = el("div", "ag-acts");
  acts.append(a.paused
    ? btn("Resume", () => api("agent_resume"), "btn small", "play")
    : btn("Pause", () => api("agent_pause"), "btn small", "pause"));
  acts.append(btn("", () => api("toggle_agent"), "icon-btn", "sidebar-simple", "Show the panel"));
  acts.append(btn("", () => api("agent_stop"), "icon-btn danger", "stop", "Stop"));
  head.append(ti, txt, acts);
  card.append(head);
  return card;
}

function stats() {
  const h = history();
  const day = Date.now() / 1000 - 86400;
  const today = h.filter((t) => (t.finished || t.started) >= day);
  const row = el("div", "ag-stats");
  const box = (n, label, cls) => { const b = el("div", `ag-stat ${cls || ""}`); b.append(el("b", "", String(n)), el("span", "", label)); return b; };
  row.append(
    box(running().length + (S?.agent?.running ? 1 : 0), "Running", "run"),
    box(live().filter((t) => t.approval).length, "Waiting for you", "warn"),
    box(today.filter((t) => t.status === "done").length, "Done today", "ok"),
    box(today.filter((t) => t.status === "failed").length, "Failed today", "bad"),
  );
  return row;
}

function overview() {
  const out = [];
  const head = el("div", "lib-head");
  head.append(el("h1", "", "Agents"));
  out.push(head, stats(), composer());
  const waiting = live().filter((t) => t.approval);
  const run = running().filter((t) => !t.approval);
  const panel = panelCard();
  if (waiting.length) { out.push(el("div", "day", "Needs your OK")); out.push(...waiting.map((t) => taskCard(t, true))); }
  out.push(el("div", "day", "Running"));
  if (!run.length && !panel) out.push(el("div", "empty", "No agents are running. Describe a task above, or ask from the agent panel (Ctrl+Shift+E)."));
  if (panel) out.push(panel);
  out.push(...run.map((t) => taskCard(t, true)));
  const recent = live().filter((t) => t.status !== "running").slice(0, 4);
  if (recent.length) {
    const h = el("div", "day ag-dayrow");
    h.append(el("span", "", "Recently finished"), btn("See all", () => { tab = "history"; render(true); }, "btn ghost small"));
    out.push(h, ...recent.map((t) => taskCard(t, true)));
  }
  return out;
}

// ------------------------------------------------------------- history

function historyView() {
  const head = el("div", "lib-head");
  head.append(el("h1", "", "History"));
  const search = el("input", "input");
  search.type = "search";
  search.placeholder = "Search runs";
  search.value = q;
  search.style.width = "200px";
  search.oninput = () => { q = search.value; render(); };
  const seg = el("div", "seg");
  for (const [id, label] of [["all", "All"], ["done", "Done"], ["failed", "Failed"], ["stopped", "Stopped"]]) {
    const b = el("button", "", label);
    b.setAttribute("aria-pressed", String(filter === id));
    b.onclick = () => { filter = id; render(); };
    seg.append(b);
  }
  head.append(seg, search);
  const all = history();
  if (all.length) head.append(btn("", () => { if (confirm("Clear the agent history?")) api("task_history_clear"); }, "icon-btn danger", "broom", "Clear history"));
  const ql = q.toLowerCase();
  const list = all.filter((t) => (filter === "all" || t.status === filter)
    && (!ql || t.goal.toLowerCase().includes(ql) || (t.answer || "").toLowerCase().includes(ql)));
  const liveIds = new Set(live().map((t) => t.id));
  const out = [head];
  if (!list.length) out.push(el("div", "empty", all.length ? "No runs match." : "Finished agent runs show up here, with their answers and steps."));
  out.push(...list.map((t) => taskCard(t, liveIds.has(t.id))));
  return out;
}

// ------------------------------------------------------------- schedules

function schedulesView() {
  const head = el("div", "lib-head");
  head.append(el("h1", "", "Schedules"));
  const out = [head];
  const list = S?.schedules || [];
  if (!list.length) {
    out.push(el("div", "empty", "Repeat an agent task: write it on the Overview, then choose Schedule…  For example, check a page for a price drop every day."));
    return out;
  }
  const box = el("div", "list");
  for (const s of list) {
    const r = el("div", "entry");
    const i = el("span", "fav");
    i.append(ic("timer"));
    const txt = el("div", "txt");
    const [type, goal] = typeOf(s.goal);
    txt.append(el("div", "t", goal), el("div", "u", `${type[0] === "general" ? "" : type[1] + " · "}every ${s.every} · next in ${s.next_in_minutes} min · ${host(s.url) || s.url}`));
    r.append(i, txt,
      btn("Run now", () => { api("schedule_run", { schedule: s.id }); tab = "overview"; render(true); }, "btn small", "play"),
      btn("", () => api("schedule_remove", { schedule: s.id }), "icon-btn danger", "trash", "Remove schedule"));
    box.append(r);
  }
  out.push(box);
  return out;
}

// ------------------------------------------------------------- activity

function activityView() {
  const head = el("div", "lib-head");
  head.append(el("h1", "", "Activity log"));
  const log = (A?.log || []).slice().reverse();
  if (log.length) head.append(btn("Clear", () => api("agent_log_clear"), "btn small", "broom"));
  const out = [head, el("div", "ag-sub", "Every page action taken by dsurf's agent and by connected tools such as dcode-ai.")];
  if (!log.length) { out.push(el("div", "empty", "No agent actions yet.")); return out; }
  const box = el("div", "list");
  for (const e of log) {
    const r = el("div", "entry");
    const i = el("span", "fav");
    i.append(ic(e.who === "dsurf agent" ? "robot" : "terminal-window"));
    const txt = el("div", "txt");
    txt.append(el("div", "t", e.what), el("div", "u", `${e.who}${e.site ? " · " + e.site : ""}`));
    const res = el("span", `ag-status ${e.result === "done" ? "ok" : e.result === "declined" || e.result === "blocked" ? "warn" : "bad"}`, e.result);
    r.append(i, txt, res, el("span", "when", ago(e.at)));
    box.append(r);
  }
  out.push(box);
  return out;
}

// ------------------------------------------------------------- render

function render(switched) {
  if (!S || !A) return;
  renderTabs();
  renderModel();
  const v = { overview, history: historyView, schedules: schedulesView, activity: activityView }[tab]();
  if (switched) { const i = $("inner"); i.classList.remove("anim-rise"); void i.offsetWidth; i.classList.add("anim-rise"); }
  // Keep typing focus and caret across re-renders.
  const a = document.activeElement;
  const sel = a && (a.matches("textarea.ag-goal") ? "textarea.ag-goal" : a.matches("input.ag-url") ? "input.ag-url" : a.type === "search" ? 'input[type="search"]' : null);
  const pos = sel ? a.selectionStart : 0;
  $("inner").replaceChildren(...v);
  if (sel) {
    const n = $("inner").querySelector(sel);
    if (n) { n.focus(); n.setSelectionRange(pos, pos); }
  }
}

let toastTimer = null;
function toast(t) {
  $("toast").replaceChildren(ic("check-circle"), el("span", "", t));
  $("toast").hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { $("toast").hidden = true; }, 2200);
}

let sig = "";
window.dsurf = {
  update(state) {
    dsurfTheme.apply(state);
    // Re-render only when agent state changed (state pushes are frequent).
    const s = JSON.stringify([state.tasks, state.schedules, state.agent]);
    S = state;
    if (s !== sig) { sig = s; render(); }
  },
  agents(data) { A = data; render(); },
  toast,
};
// Running times tick.
setInterval(() => { if (tab === "overview" && running().length && !document.activeElement.matches("textarea, input")) render(); }, 1000);
$("close").onclick = () => dsurfClosePage(api);
document.addEventListener("keydown", (e) => { if (e.key === "Escape") dsurfClosePage(api, true); });
api("agents_ready");
