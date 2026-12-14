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

function centerLink() {
  const b = el("button", "chip-btn center-link");
  b.append(dsurfIcons.ic("robot", "sm"), "Open Agent Center");
  b.onclick = () => api("open_agents");
  return b;
}

function renderInbox() {
  const tasks = (S && S.tasks) || [];
  const n = (S && S.inbox_unread) || 0;
  $("inbox-badge").hidden = !n;
  $("inbox-badge").textContent = String(n);
  if (!tasks.length) {
    $("inbox").replaceChildren(centerLink(), ...renderSchedules(), el("div", "muted", "No background tasks yet. Tick “Background” and send a task: it runs in the isolated agent profile while you keep browsing."));
    return;
  }
  $("inbox").replaceChildren(centerLink(), ...renderSchedules(), ...tasks.map((t) => {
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
      btns.append(allow);
      if (t.approval_always) {
        const always = el("button", "allow", "Always allow");
        always.title = "Don't ask again for this kind of action";
        always.onclick = () => api("task_approve", { task: t.id, allow: true, always: true });
        btns.append(always);
      }
      btns.append(deny);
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
  $("model-name").textContent = a.model || (a.backend === "dcode" ? "dcode-ai" : "");
  $("model").hidden = !a.has_key;
  running = !!a.running;
  $("stop").hidden = !running;
  for (const b of document.querySelectorAll(".pause-chip")) {
    b.replaceChildren(dsurfIcons.ic(a.paused ? "play" : "pause", "sm"), a.paused ? "Continue" : "Pause");
    b.title = a.paused ? "Hand the tab back to the agent" : "Take over: the agent waits until you continue";
  }
  $("usage").hidden = running || innerWidth < 380;
  $("send").disabled = (running && !$("bg").checked) || !a.has_key;
  const nav = S.nav;
  $("ctx-text").textContent = nav ? (nav.title || nav.url) : "No tab";
  const host = nav && /^https?:/.test(nav.url || "") ? new URL(nav.url).origin : "";
  if ($("ctx-icon").dataset.h !== host) {
    $("ctx-icon").dataset.h = host;
    if (host) {
      const img = el("img");
      img.alt = "";
      img.src = `${host}/favicon.ico`;
      img.onerror = () => img.replaceWith(dsurfIcons.ic("globe-simple", "sm"));
      $("ctx-icon").replaceChildren(img);
    } else $("ctx-icon").replaceChildren(dsurfIcons.ic("globe-simple", "sm"));
  }
  if (running && current) current.started = true;
  if (!running && current && current.started && current.live.isConnected) {
    // Ended without an answer (stopped): say so, unless the answer is
    // still on its way.
    const turn = current;
    setTimeout(() => {
      if (running || current !== turn || !turn.live.isConnected || turn.answer || turn.answerBox.querySelector(".error")) return;
      turn.answerBox.append(el("div", "muted stopped", "Stopped."));
      finishTurn();
    }, 700);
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
  ask(text, mode);
  $("input").value = "";
  autosize();
}

// One turn: the question bubble, then the answer card with a live step
// timeline ("Clicking Login…") that folds into "N steps" when done.
function userBubble(text, m) {
  const msg = el("div", "msg user");
  msg.append(el("div", "bubble", text), el("div", "meta", m === "act" ? "Agent task" : "Question"));
  return msg;
}
function agentHead() {
  const h = el("div", "who");
  const av = el("span", "avatar");
  av.append(dsurfIcons.ic("sparkle", "sm"));
  h.append(av, el("span", "", "dsurf"));
  return h;
}
function ask(text, m) {
  $("empty") && $("empty").remove();
  $("thread").append(userBubble(text, m));
  const reply = el("div", "msg agent");
  const details = el("details", "steps");
  const sum = el("summary");
  sum.append(dsurfIcons.ic("list", "sm"), el("span", "n", "Steps"));
  details.append(sum);
  details.open = true;
  details.hidden = true;
  const live = el("div", "live");
  live.append(el("span", "dot"), el("span", "t", m === "act" ? "Working…" : "Reading the page…"));
  // Pause = take over: the agent waits before its next step until you
  // hand the tab back with Continue.
  const pauseChip = el("button", "chip-btn ghost pause-chip");
  pauseChip.onclick = () => api(S && S.agent && S.agent.paused ? "agent_resume" : "agent_pause");
  const stopChip = el("button", "chip-btn ghost");
  stopChip.append(dsurfIcons.ic("stop", "sm"), "Stop");
  stopChip.onclick = () => api("agent_stop");
  live.append(pauseChip, stopChip);
  const answerBox = el("div", "answer-box");
  reply.append(agentHead(), details, answerBox, live);
  $("thread").append(reply);
  current = { q: text, mode: m, details, sum, live, answerBox, reply, answer: "", n: 0 };
  usage.input = 0; usage.output = 0; usage.cost = 0; usage.priced = false; $("usage").textContent = "";
  api("agent_run", { text, mode: m, history: history.slice(-4) });
  scrollDown();
}

// Links in an answer, shown as small cards under it.
function sourceCards(text) {
  const seen = new Set();
  const out = [];
  const re = /\[([^\]]{1,120})\]\((https?:\/\/[^\s)]+)\)|(https?:\/\/[^\s)<>\]]+)/g;
  let m;
  while ((m = re.exec(text)) && out.length < 4) {
    const url = (m[2] || m[3] || "").replace(/[.,;:]+$/, "");
    let u;
    try { u = new URL(url); } catch { continue; }
    if (seen.has(u.href)) continue;
    seen.add(u.href);
    const card = el("button", "source");
    const fav = el("img");
    fav.alt = "";
    fav.src = `${u.origin}/favicon.ico`;
    fav.onerror = () => fav.replaceWith(dsurfIcons.ic("globe-simple", "sm"));
    const t = el("span", "st");
    t.append(el("span", "sd", u.hostname.replace(/^www\./, "")), el("span", "sn", m[1] || u.pathname.replace(/\/$/, "") || u.hostname));
    card.append(fav, t);
    card.title = u.href;
    card.onclick = () => api("open_url", { url: u.href, new_tab: true });
    out.push(card);
  }
  if (!out.length) return null;
  const box = el("div", "sources");
  box.append(...out);
  return box;
}

function answerActions(q, a, m) {
  const more = el("div", "answer-acts");
  const chip = (ic, label, title, fn) => {
    const b = el("button", "chip-btn");
    b.append(dsurfIcons.ic(ic, "sm"), label);
    b.title = title;
    b.onclick = fn;
    return b;
  };
  more.append(
    chip("copy", "Copy", "Copy the answer", (e) => {
      navigator.clipboard.writeText(a).catch(() => {});
      e.currentTarget.lastChild.textContent = "Copied";
    }),
    chip("arrow-clockwise", "Retry", "Ask again", () => { if (!running) ask(q, m); }),
    chip("tree-structure", "Continue in Work", "Carry this to the Work canvas, where helpers can dig deeper", () => api("continue_in_work", { q, a })),
  );
  return more;
}

const SUGGEST = [
  ["article", "Summarize this page", "ask", "Summarize this page in a few bullet points."],
  ["list", "Key facts and numbers", "ask", "List the key facts, names, dates and numbers on this page."],
  ["question", "What should I know?", "ask", "What are the important things I should know from this page, and anything that looks wrong or risky?"],
  ["columns", "Compare my open tabs", "compare", ""],
  ["calendar-check", "Find key dates and deadlines", "ask", "List every date, deadline and time-sensitive item on this page, soonest first."],
  ["cursor-click", "Do something here…", "act", ""],
];
function renderSuggest() {
  const box = $("suggest");
  if (!box) return;
  box.replaceChildren(...SUGGEST.map(([ic, label, m, prompt]) => {
    const b = el("button", "suggest");
    b.append(dsurfIcons.ic(ic, "sm"), el("span", "", label));
    b.onclick = () => {
      // Compare: dsurf gathers the tabs' text first, then asks.
      if (m === "compare") { if (!running) api("agent_compare_tabs"); return; }
      setMode(m);
      if (prompt && !running) ask(prompt, m);
      else $("input").focus();
    };
    return b;
  }));
}

function autosize() {
  const i = $("input");
  i.style.height = "auto";
  i.style.height = Math.min(i.scrollHeight, 160) + "px";
}

$("send").onclick = send;
$("stop").onclick = () => api("agent_stop");
$("close").onclick = () => api("toggle_agent");
$("model").onclick = () => api("open_settings", { pane: "agent" });
$("use-dcode").onclick = () => api("agent_backend", { text: "dcode" });
$("other-provider").onclick = () => api("open_settings", { pane: "agent" });
$("new-chat").onclick = () => {
  if (running) return;
  api("agent_new_chat", {});
  history.length = 0;
  chatId = null;
  setView("chat");
  $("thread").replaceChildren();
  const e = el("div"); e.id = "empty";
  const sg = el("div"); sg.id = "suggest";
  e.append((() => { const b = el("div", "big"); b.append(dsurfIcons.ic("sparkle", "xl")); return b; })(), el("h2", "", "New chat"), sg);
  $("thread").append(e);
  renderSuggest();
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
    const reply = el("div", "msg agent");
    reply.append(agentHead(), markdown(t.a));
    const src = sourceCards(t.a);
    if (src) reply.append(src);
    reply.append(answerActions(t.q, t.a, t.mode));
    nodes.push(userBubble(t.q, t.mode), reply);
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
      if (typeof e.cost === "number") { usage.cost = (usage.cost || 0) + e.cost; usage.priced = true; }
      const money = usage.priced ? " · $" + (usage.cost < 0.01 ? usage.cost.toFixed(4) : usage.cost.toFixed(2)) : "";
      $("usage").textContent = `${(usage.input / 1000).toFixed(1)}k in · ${(usage.output / 1000).toFixed(1)}k out${money}`;
      $("usage").title = usage.priced ? "Cost at list prices for this run" : "";
      return;
    }
    if (e.kind === "done") {
      current.answer = e.answer;
      current.answerBox.replaceChildren(markdown(e.answer));
      const src = sourceCards(e.answer);
      if (src) current.answerBox.append(src);
      current.answerBox.append(answerActions(current.q, e.answer, current.mode));
      finishTurn();
      history.push({ q: current.q, a: e.answer });
      saveChat(current.q, e.answer);
    } else if (e.kind === "error") {
      const err = el("div", "error");
      err.append(dsurfIcons.ic("warning", "sm"), el("span", "", e.text));
      const q = current.q, m = current.mode;
      const retry = el("button", "chip-btn");
      retry.append(dsurfIcons.ic("arrow-clockwise", "sm"), "Retry");
      retry.onclick = () => { if (!running) ask(q, m); };
      err.append(retry);
      current.answerBox.append(err);
      finishTurn();
    } else {
      current.details.hidden = false;
      current.n += 1;
      const text = e.kind === "blocked" ? `Blocked: ${e.text} — ${e.reason}` : e.text;
      const row = el("div", `step ${e.kind}`);
      row.append(dsurfIcons.ic(e.kind === "blocked" ? "shield-slash" : e.kind === "note" ? "info" : "cursor-click", "sm"), el("span", "", text));
      for (const prev of current.details.querySelectorAll(".step.now")) prev.classList.remove("now");
      if (e.kind === "action") row.classList.add("now");
      current.details.append(row);
      current.sum.querySelector(".n").textContent = `${current.n} ${current.n === 1 ? "step" : "steps"}`;
      // The live line says what is happening right now.
      if (e.kind !== "note") current.live.querySelector(".t").textContent = text.length > 80 ? text.slice(0, 79) + "…" : text;
    }
    scrollDown();
  },
  // `canAlways`: the agent can remember the answer (dcode-ai), so offer
  // "Always allow" too.
  agentApproval(why, canAlways) {
    const card = el("div", "approval");
    card.append(el("div", "q", "The agent wants to:"), el("div", "", why));
    const btns = el("div", "btns");
    const allow = el("button", "allow", "Allow");
    const deny = el("button", "", "Deny");
    const answer = (ok, always) => {
      api("agent_approve", { allow: ok, always: !!always });
      card.replaceWith(el("div", "step", always ? "Always allowed" : ok ? "Allowed" : "Denied"));
    };
    allow.onclick = () => answer(true);
    deny.onclick = () => answer(false);
    btns.append(allow);
    if (canAlways) {
      const always = el("button", "allow", "Always allow");
      always.title = "Don't ask again for this kind of action";
      always.onclick = () => answer(true, true);
      btns.append(always);
    }
    btns.append(deny);
    card.append(btns);
    (current ? current.reply : $("thread")).append(card);
    deny.focus();
    scrollDown();
  },
  // A question with choices from the agent (dcode-ai's ask_question): pick
  // one (or several), write your own, or take its suggestion.
  agentQuestion(q) {
    const card = el("div", "approval question");
    if (q.header) card.append(el("div", "qh", q.header));
    card.append(el("div", "q", q.prompt || "The agent asks:"));
    const picked = new Set();
    const opts = el("div", "qopts");
    const done = (label, args) => {
      api("agent_answer", args);
      card.replaceWith(el("div", "step", `Answered: ${label}`));
    };
    for (const o of q.options || []) {
      const b = el("button", "qopt");
      b.append(el("b", "", o.label));
      if (o.description) b.append(el("span", "", o.description));
      b.onclick = () => {
        if (!q.multi_select) { done(o.label, { optionIds: [o.id] }); return; }
        picked.has(o.id) ? picked.delete(o.id) : picked.add(o.id);
        b.classList.toggle("on", picked.has(o.id));
        send.disabled = !picked.size;
      };
      opts.append(b);
    }
    card.append(opts);
    const btns = el("div", "btns");
    const send = el("button", "allow", "Send");
    if (q.multi_select) {
      send.disabled = true;
      send.onclick = () => done((q.options || []).filter((o) => picked.has(o.id)).map((o) => o.label).join(", "), { optionIds: [...picked] });
      btns.append(send);
    }
    if (q.allow_custom !== false) {
      const own = el("input", "qown");
      own.placeholder = "Or write your own answer…";
      own.onkeydown = (e) => { if (e.key === "Enter" && own.value.trim()) done(own.value.trim(), { text: own.value.trim() }); };
      const go = el("button", "", "Answer");
      go.onclick = () => { if (own.value.trim()) done(own.value.trim(), { text: own.value.trim() }); };
      card.append(own);
      btns.append(go);
    }
    if (q.suggested_answer) {
      const sug = el("button", "", `Use suggestion: ${q.suggested_answer.length > 40 ? q.suggested_answer.slice(0, 39) + "…" : q.suggested_answer}`);
      sug.title = q.suggested_answer;
      sug.onclick = () => done(q.suggested_answer, { suggested: true });
      btns.append(sug);
    }
    card.append(btns);
    (current ? current.reply : $("thread")).append(card);
    scrollDown();
  },
  focus() { $("input").focus(); },
  askNow(text) {
    if (running) { $("input").value = text; autosize(); $("input").focus(); return; }
    ask(text, mode === "act" ? "act" : "ask");
  },
};

// A turn ended: drop the live line, fold the steps.
function finishTurn() {
  if (!current) return;
  current.live.remove();
  current.details.open = false;
  for (const s of current.details.querySelectorAll(".step.now")) s.classList.remove("now");
}
renderSuggest();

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
