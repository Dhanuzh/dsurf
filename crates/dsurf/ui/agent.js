// dsurf agent panel (right side, VS Code-style chat).
"use strict";

const W = new URLSearchParams(location.search).get("w");
const $ = (id) => document.getElementById(id);
let S = null;
let mode = "ask";
let running = false;
let current = null; // {steps, stepsBox, answerBox} of the running turn
const history = []; // [{q, a}] finished turns, sent back as context
const usage = { input: 0, output: 0 };

function api(cmd, args = {}) {
  fetch(`/api?w=${W}&c=${encodeURIComponent(JSON.stringify({ cmd, ...args }))}`).catch(() => {});
}

function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

// Minimal, safe Markdown: builds DOM nodes, never innerHTML with model text.
function markdown(text) {
  const root = dsurfMarkdown(text, (url) => api("open_url", { url, new_tab: true }));
  root.classList.add("answer");
  return root;
}

function scrollDown() {
  const t = $("thread");
  t.scrollTop = t.scrollHeight;
}

function setMode(m) {
  mode = m;
  for (const b of $("modes").children) b.setAttribute("aria-checked", String(b.dataset.mode === m));
  $("input").placeholder = m === "ask" ? "Ask about this page…" : "Tell the agent what to do in this tab…";
}

let view = "chat";
function setView(v) {
  view = v;
  for (const b of $("tabs").children) b.setAttribute("aria-selected", String(b.dataset.view === v));
  $("inbox").hidden = v !== "inbox";
  $("thread").hidden = v !== "chat";
  $("history").hidden = v !== "history";
  if (v === "inbox") api("inbox_seen");
  if (v === "history") api("chats_list");
}

function renderSchedules() {
  const list = (S && S.schedules) || [];
  if (!list.length) return [];
  const out = [el("h3", "", "Scheduled")];
  for (const sc of list) {
    const row = el("div", "sched");
    row.append(el("span", "g", sc.goal), el("span", "muted", `every ${sc.every} · next in ${sc.next_in_minutes} min`));
    const run = el("button", "", "Run now"); run.onclick = () => api("schedule_run", { schedule: sc.id });
    const rm = el("button", ""); rm.append(dsurfIcons.ic("x", "sm")); rm.title = "Remove"; rm.onclick = () => api("schedule_remove", { schedule: sc.id });
    row.append(run, rm);
    out.push(row);
  }
  out.push(el("h3", "", "Tasks"));
  return out;
}

function renderInbox() {
  const tasks = (S && S.tasks) || [];
  const n = (S && S.inbox_unread) || 0;
  $("inbox-badge").hidden = !n;
  $("inbox-badge").textContent = String(n);
  if (!tasks.length) {
    $("inbox").replaceChildren(...renderSchedules(), el("div", "muted", "No background tasks yet. Tick “Background” and send a task: it runs in the isolated agent profile while you keep browsing."));
    return;
  }
  $("inbox").replaceChildren(...renderSchedules(), ...tasks.map((t) => {
    const c = el("div", "task" + (t.unread ? " unread" : ""));
    const head = el("div", "head");
    head.append(el("span", "goal", t.goal), el("span", "badge " + t.status, t.status));
    c.append(head);
    if (t.steps.length) {
      const d = el("details", "steps");
      d.append(el("summary", "", `${t.steps.length} steps`));
      for (const s of t.steps) d.append(el("div", "step", s));
      c.append(d);
    }
    if (t.answer) c.append(markdown(t.answer));
    if (t.approval) {
      const a = el("div", "approval");
      a.append(el("div", "q", "This task wants to:"), el("div", "", t.approval));
      const btns = el("div", "btns");
      const allow = el("button", "allow", "Allow");
      const deny = el("button", "", "Deny");
      allow.onclick = () => api("task_approve", { task: t.id, allow: true });
      deny.onclick = () => api("task_approve", { task: t.id, allow: false });
      btns.append(allow, deny);
      a.append(btns);
      c.append(a);
    }
    const act = el("div", "actions");
    const mk = (txt, cmd) => { const b = el("button", "", txt); b.onclick = () => api(cmd, { task: t.id }); return b; };
    act.append(mk("Open tab", "task_open"));
    if (t.status === "running") act.append(mk("Stop", "task_stop"));
    else act.append(mk("Dismiss", "task_dismiss"));
    c.append(act);
    return c;
  }));
}

function render() {
  if (!S) return;
  renderInbox();
  const a = S.agent || {};
  $("setup").hidden = !!a.has_key;
  if (document.activeElement !== $("engine")) $("engine").value = a.backend || "claude";
  running = !!a.running;
  $("stop").hidden = !running;
  $("send").disabled = (running && !$("bg").checked) || !a.has_key;
  const nav = S.nav;
  $("ctx-text").textContent = nav ? (nav.title || nav.url) : "No tab";
  if (!running) {
    const t = $("thread").querySelector(".thinking");
    if (t) t.remove();
  }
}

function send() {
  const text = $("input").value.trim();
  if (!text) return;
  const every = Number($("repeat").value);
  if (every > 0) {
    api("schedule_add", { text, every_minutes: every });
    api("agent_run", { text, mode: "act", background: true });
    $("input").value = "";
    $("repeat").value = "0";
    autosize();
    setView("inbox");
    return;
  }
  if ($("bg").checked) {
    api("agent_run", { text, mode: "act", background: true });
    $("input").value = "";
    autosize();
    setView("inbox");
    return;
  }
  if (running) return;
  $("empty") && $("empty").remove();
  const msg = el("div", "msg user");
  msg.append(el("div", "meta", mode === "act" ? "Agent" : "Ask"), el("div", "bubble", text));
  $("thread").append(msg);
  const reply = el("div", "msg agent");
  const details = el("details", "steps");
  details.append(el("summary", "", "Steps"));
  details.hidden = true;
  const answerBox = el("div");
  reply.append(details, answerBox, el("div", "thinking", mode === "act" ? "Working…" : "Reading the page…"));
  $("thread").append(reply);
  current = { q: text, details, answerBox, reply, answer: "" };
  usage.input = 0; usage.output = 0; $("usage").textContent = "";
  api("agent_run", { text, mode, history: history.slice(-4) });
  $("input").value = "";
  autosize();
  scrollDown();
}

function autosize() {
  const i = $("input");
  i.style.height = "auto";
  i.style.height = Math.min(i.scrollHeight, 160) + "px";
}

$("send").onclick = send;
$("stop").onclick = () => api("agent_stop");
$("close").onclick = () => api("toggle_agent");
$("engine").onchange = () => api("agent_backend", { text: $("engine").value });
$("use-dcode").onclick = () => api("agent_backend", { text: "dcode" });
$("new-chat").onclick = () => {
  if (running) return;
  api("agent_new_chat", {});
  history.length = 0;
  chatId = null;
  setView("chat");
  $("thread").replaceChildren();
  const e = el("div"); e.id = "empty";
  e.append((() => { const b = el("div", "big"); b.append(dsurfIcons.ic("sparkle", "xl")); return b; })(), el("p", "", "New chat. Ask about the page or give the agent a task."));
  $("thread").append(e);
};
$("input").addEventListener("input", autosize);
$("input").addEventListener("keydown", (e) => {
  if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); send(); }
});
for (const b of $("modes").children) b.onclick = () => setMode(b.dataset.mode);
for (const b of $("tabs").children) b.onclick = () => setView(b.dataset.view);
$("bg").onchange = () => { if ($("bg").checked) setMode("act"); };
$("key-form").addEventListener("submit", (e) => {
  e.preventDefault();
  api("agent_set_key", { text: $("key").value });
  $("key").value = "";
});

// ---------------------------------------------------------------- chat history
// Each finished turn is saved (per profile) so past chats can be reopened
// and continued from the History tab.
let chatId = null;
let chats = [];
let restored = false;
function saveChat(q, a) {
  if (!chatId) chatId = Date.now();
  api("chats_save", { id: chatId, turn: { q, a, mode } });
}
function when(ms) {
  const d = new Date(ms), now = new Date();
  return d.toDateString() === now.toDateString()
    ? d.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" })
    : d.toLocaleDateString(undefined, { month: "short", day: "numeric" });
}
function openChat(c) {
  if (running) return;
  chatId = c.id;
  history.length = 0;
  const nodes = [];
  for (const t of c.turns) {
    history.push({ q: t.q, a: t.a });
    const msg = el("div", "msg user");
    msg.append(el("div", "meta", t.mode === "act" ? "Agent" : "Ask"), el("div", "bubble", t.q));
    const reply = el("div", "msg agent");
    reply.append(markdown(t.a));
    nodes.push(msg, reply);
  }
  $("thread").replaceChildren(...nodes);
  setView("chat");
  scrollDown();
}
function renderHistory() {
  const box = $("history");
  if (!chats.length) { box.replaceChildren(el("div", "muted hist-empty", "Your chats appear here after the first answer.")); return; }
  box.replaceChildren(...chats.map((c) => {
    const r = el("div", "chat-row" + (c.id === chatId ? " on" : ""));
    const t = el("div", "ct");
    t.append(el("div", "q", c.title), el("div", "d", `${when(c.at)} · ${c.turns.length} ${c.turns.length === 1 ? "message" : "messages"}`));
    const del = el("button", "del");
    del.title = "Delete chat";
    del.append(dsurfIcons.ic("trash", "sm"));
    del.onclick = (e) => { e.stopPropagation(); api("chats_delete", { id: c.id }); };
    r.append(t, del);
    r.onclick = () => openChat(c);
    return r;
  }));
}

window.dsurf = {
  chats(list) {
    chats = Array.isArray(list) ? list : [];
    renderHistory();
    // Reopening the panel shows the last chat again.
    if (!restored) {
      restored = true;
      if (chats[0] && !current && !$("thread").querySelector(".msg") && Date.now() - chats[0].at < 12 * 3600 * 1000) openChat(chats[0]);
    }
  },
  update(state) { S = state; window.dsurfTheme && dsurfTheme.apply(state); render(); },
  agentEvent(e) {
    if (!current) return;
    if (e.kind === "usage") {
      usage.input += e.input; usage.output += e.output;
      $("usage").textContent = `${(usage.input / 1000).toFixed(1)}k in · ${(usage.output / 1000).toFixed(1)}k out`;
      return;
    }
    if (e.kind === "done") {
      current.answer = e.answer;
      current.answerBox.replaceChildren(markdown(e.answer));
      const q = current.q, a = e.answer;
      const more = el("div", "answer-acts");
      const cont = el("button", "chip-btn");
      cont.append(dsurfIcons.ic("tree-structure", "sm"), "Continue in Work");
      cont.title = "Carry this question and answer to the Work canvas, where helpers can dig deeper";
      cont.onclick = () => api("continue_in_work", { q, a });
      const copy = el("button", "chip-btn");
      copy.append(dsurfIcons.ic("copy", "sm"), "Copy");
      copy.onclick = () => navigator.clipboard.writeText(a).catch(() => {});
      more.append(cont, copy);
      current.answerBox.append(more);
      history.push({ q: current.q, a: e.answer });
      saveChat(current.q, e.answer);
    } else if (e.kind === "error") {
      current.answerBox.append(el("div", "error", e.text));
    } else {
      current.details.hidden = false;
      const text = e.kind === "blocked" ? `Blocked: ${e.text} — ${e.reason}` : e.text;
      current.details.append(el("div", `step ${e.kind}`, text));
      if (e.kind === "note") current.details.open = true;
    }
    scrollDown();
  },
  agentApproval(why) {
    const card = el("div", "approval");
    card.append(el("div", "q", "The agent wants to:"), el("div", "", why));
    const btns = el("div", "btns");
    const allow = el("button", "allow", "Allow");
    const deny = el("button", "", "Deny");
    const answer = (ok) => { api("agent_approve", { allow: ok }); card.replaceWith(el("div", "step", ok ? "Allowed" : "Denied")); };
    allow.onclick = () => answer(true);
    deny.onclick = () => answer(false);
    btns.append(allow, deny);
    card.append(btns);
    (current ? current.reply : $("thread")).append(card);
    deny.focus();
    scrollDown();
  },
  focus() { $("input").focus(); },
};

setMode("ask");
api("agent_ready");

// Drag the panel's left edge to resize it; saved on release.
(() => {
  const r = document.getElementById("resizer");
  if (!r) return;
  let start = null, raf = 0, pending = 0;
  const width = (e) => Math.round(Math.min(900, Math.max(300, start.w - (e.screenX - start.x))));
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
    if (!raf) raf = requestAnimationFrame(() => { raf = 0; api("dock_drag", { width: pending }); });
  });
  const end = (e) => {
    if (!start) return;
    const w = width(e);
    start = null;
    r.classList.remove("drag");
    document.body.classList.remove("resizing");
    api("pref_set", { patch: { agent_width: w } });
  };
  r.addEventListener("pointerup", end);
  r.addEventListener("pointercancel", end);
  r.addEventListener("dblclick", () => api("pref_set", { patch: { agent_width: 380 } }));
})();

api("chats_list");
