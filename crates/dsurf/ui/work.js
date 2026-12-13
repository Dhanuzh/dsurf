// dsurf Work: describe an outcome; helpers browse in parallel and every
// step, page and result is laid out on a pannable, zoomable canvas.
"use strict";

const W = new URLSearchParams(location.search).get("w");
const $ = (id) => document.getElementById(id);
const ic = (n, c) => dsurfIcons.ic(n, c);
let D = null; // {works, work, model, dcode}
const view = { x: 40, y: 40, k: 1, user: false };
const cards = new Map(); // node id -> element
let shownWork = null;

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
function host(url) { try { return new URL(url).hostname.replace(/^www\./, ""); } catch { return ""; } }
function when(secs) {
  const d = new Date(secs * 1000), now = new Date();
  return d.toDateString() === now.toDateString()
    ? d.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" })
    : d.toLocaleDateString(undefined, { month: "short", day: "numeric" });
}
const STATUS = { planning: "Planning", running: "Working", writing: "Writing up", done: "Done", failed: "Failed", stopped: "Stopped" };

// ---------------------------------------------------------------- markdown
// Small, safe renderer: text only (no HTML), headings, lists, tables, code,
// bold/italic/code spans, links opened as tabs.
function markdown(text) {
  return dsurfMarkdown(text, (url) => api("open_url", { url, new_tab: true }));
}

// ---------------------------------------------------------------- rail

function renderRail() {
  const cur = D.work && D.work.id;
  $("list").replaceChildren(...D.works.map((w) => {
    const b = el("button", "wk" + (w.id === cur ? " on" : ""));
    const s = el("span", "dot " + w.status);
    const t = el("span", "wt");
    t.append(el("span", "n", w.title), el("span", "d", `${STATUS[w.status] || w.status} · ${when(w.created)}`));
    b.append(s, t);
    b.onclick = () => api("work_select", { work: w.id });
    return b;
  }));
  if (!D.works.length) $("list").append(el("div", "rail-empty", "Your works appear here."));
}

// ---------------------------------------------------------------- canvas

const COL = { goal: 0, helper: 380, source: 760, answer: 1120, tasks: 1720 };
const WIDTH = { goal: 300, helper: 320, source: 280, answer: 560, tasks: 300 };

function cardFor(n, work) {
  const c = el("div", "card " + n.kind + (n.status ? " st-" + n.status : ""));
  c.dataset.id = n.id;
  c.style.width = WIDTH[n.kind] + "px";
  const head = el("div", "ch");
  const kindIcon = { goal: "target", helper: "robot", source: "globe-simple", answer: "lightbulb", tasks: "list-checks" }[n.kind] || "note";
  const hi = el("span", "kic");
  if (n.kind === "helper" && n.status === "running") hi.classList.add("busy");
  hi.append(ic(n.kind === "helper" && n.status === "done" ? "check-circle" : kindIcon, "sm"));
  head.append(hi);
  if (n.kind === "source") {
    const f = el("img", "sfav");
    f.alt = "";
    try { f.src = new URL(n.url).origin + "/favicon.ico"; } catch {}
    f.onerror = () => f.remove();
    head.replaceChildren(f.src ? f : hi);
    head.append(el("span", "ct", n.title || host(n.url)));
  } else {
    head.append(el("span", "ct", n.kind === "goal" ? "Goal" : n.title));
  }
  if (n.kind === "helper") head.append(el("span", "chip " + n.status, STATUS[n.status] || n.status));
  c.append(head);
  const body = el("div", "cb");
  if (n.kind === "goal") body.append(el("p", "goal-text", n.text));
  if (n.kind === "helper") {
    body.append(el("p", "part", n.text));
    const steps = el("ol", "steps");
    for (const s of n.steps.slice(-5)) steps.append(el("li", "", s));
    if (n.steps.length) body.append(steps);
    const acts = el("div", "acts");
    if (n.task) {
      const watch = el("button", "btn small");
      watch.append(ic("eye", "sm"), "Watch");
      watch.onclick = () => api("work_watch", { task: n.task });
      acts.append(watch);
    }
    if (n.url) {
      const more = el("button", "btn small ghost");
      more.append(ic("note", "sm"), "Finding");
      more.onclick = () => { const f = c.querySelector(".finding"); if (f) f.hidden = !f.hidden; layout(work); };
      acts.append(more);
      const f = markdown(n.url);
      f.classList.add("finding");
      f.hidden = true;
      body.append(f);
    }
    if (acts.childElementCount) body.append(acts);
  }
  if (n.kind === "source") {
    body.append(el("div", "host", host(n.url)));
    c.title = n.url;
    c.classList.add("link");
    c.onclick = (e) => { if (!c.dataset.dragged) api("open_url", { url: n.url, new_tab: true }); };
  }
  if (n.kind === "answer") {
    body.append(markdown(n.text));
    const acts = el("div", "acts");
    const copy = el("button", "btn small");
    copy.append(ic("copy", "sm"), "Copy");
    copy.onclick = () => { navigator.clipboard.writeText(n.text).then(() => toast("Copied"), () => {}); };
    acts.append(copy);
    body.append(acts);
  }
  if (n.kind === "tasks") {
    const add = el("button", "btn small");
    add.append(ic("check-square", "sm"), "Add to my tasks");
    add.onclick = () => api("work_tasks_add", { work: work.id });
    body.append(add);
    n.items.forEach(([t, done], i) => {
      const row = el("label", "task" + (done ? " done" : ""));
      const cb = el("input");
      cb.type = "checkbox";
      cb.checked = done;
      cb.onchange = () => api("work_task_toggle", { work: work.id, index: i });
      row.append(cb, el("span", "", t));
      body.append(row);
    });
  }
  c.append(body);
  dragCard(c, head, work, n);
  return c;
}

function sig(n) { return JSON.stringify([n.kind, n.title, n.text, n.url, n.status, n.steps, n.items, n.task]); }

function layout(work) {
  // Columns; helpers stacked, each helper's pages beside it, answer and
  // next steps on the right. User-placed cards keep their place.
  const gap = 22;
  const h = (id) => (cards.get(id) ? cards.get(id).offsetHeight : 100);
  const pos = {};
  const helpers = work.nodes.filter((n) => n.kind === "helper");
  let y = 0;
  for (const hp of helpers) {
    const srcs = work.nodes.filter((n) => n.kind === "source" && n.parent === hp.id);
    const srcH = srcs.reduce((a, s) => a + h(s.id) + 12, -12);
    const block = Math.max(h(hp.id), srcH);
    pos[hp.id] = [COL.helper, y];
    let sy = y;
    for (const s of srcs) { pos[s.id] = [COL.source, sy]; sy += h(s.id) + 12; }
    y += block + gap * 2;
  }
  const total = Math.max(y - gap * 2, h("goal"));
  pos.goal = [COL.goal, Math.max(0, total / 2 - h("goal") / 2)];
  const anyPages = work.nodes.some((n) => n.kind === "source");
  const ansX = anyPages ? COL.answer : COL.source;
  pos.answer = [ansX, 0];
  pos.tasks = [ansX + WIDTH.answer + 60, 0];
  for (const n of work.nodes) {
    const p = n.pos || pos[n.id] || [0, 0];
    const c = cards.get(n.id);
    if (c) c.style.transform = `translate(${p[0]}px, ${p[1]}px)`;
    n._p = p;
  }
  drawEdges(work);
}

function drawEdges(work) {
  const svg = $("edges");
  const byId = Object.fromEntries(work.nodes.map((n) => [n.id, n]));
  const paths = [];
  for (const n of work.nodes) {
    for (const pid of String(n.parent || "").split(",").filter(Boolean)) {
      const p = byId[pid];
      const a = cards.get(pid), b = cards.get(n.id);
      if (!p || !a || !b) continue;
      const x1 = p._p[0] + a.offsetWidth, y1 = p._p[1] + Math.min(28, a.offsetHeight / 2);
      const x2 = n._p[0], y2 = n._p[1] + Math.min(28, b.offsetHeight / 2);
      const dx = Math.max(40, (x2 - x1) / 2);
      const live = n.kind === "helper" && n.status === "running" || n.kind === "source" && p.status === "running";
      paths.push(`<path class="${live ? "live" : ""}" d="M${x1},${y1} C${x1 + dx},${y1} ${x2 - dx},${y2} ${x2},${y2}"/>`);
    }
  }
  svg.innerHTML = paths.join("");
}

function renderWork() {
  const work = D.work;
  const has = !!work;
  $("empty").hidden = has;
  $("zoom").hidden = !has;
  $("w-title").textContent = has ? work.title : "Work";
  $("w-status").textContent = has ? STATUS[work.status] || work.status : "";
  $("w-status").className = "chip " + (has ? work.status : "");
  $("w-status").hidden = !has;
  $("stop").hidden = !(has && ["planning", "running", "writing"].includes(work.status));
  $("del").hidden = !has || ["planning", "running", "writing"].includes(work.status);
  const world = $("nodes");
  if (!has) { world.replaceChildren(); cards.clear(); $("edges").innerHTML = ""; shownWork = null; return; }
  if (shownWork !== work.id) { world.replaceChildren(); cards.clear(); shownWork = work.id; view.user = false; }
  const keep = new Set();
  for (const n of work.nodes) {
    keep.add(n.id);
    const s = sig(n);
    const old = cards.get(n.id);
    if (old && old._sig === s) continue;
    const c = cardFor(n, work);
    c._sig = s;
    if (old) { c.style.transform = old.style.transform; old.replaceWith(c); }
    else { c.classList.add("enter"); world.append(c); }
    cards.set(n.id, c);
  }
  for (const [id, c] of cards) if (!keep.has(id)) { c.remove(); cards.delete(id); }
  if (work.status === "planning" && !world.querySelector(".planning")) {
    const p = el("div", "card planning");
    p.append(el("span", "spin"), el("span", "", "Planning the work…"));
    p.style.transform = `translate(${COL.helper}px, 0px)`;
    world.append(p);
  } else if (work.status !== "planning") world.querySelector(".planning")?.remove();
  if (work.status === "writing" && !world.querySelector(".writing")) {
    const p = el("div", "card writing");
    p.append(el("span", "spin"), el("span", "", "Writing up the result…"));
    p.style.transform = `translate(${COL.answer}px, 0px)`;
    world.append(p);
  } else if (work.status !== "writing") world.querySelector(".writing")?.remove();
  layout(work);
  if (!view.user) fit(false);
}

// ---------------------------------------------------------------- pan / zoom / drag

function apply() {
  $("world").style.transform = `translate(${view.x}px, ${view.y}px) scale(${view.k})`;
  $("z-val").textContent = Math.round(view.k * 100) + "%";
}
function zoomAt(k, cx, cy) {
  k = Math.min(2, Math.max(0.25, k));
  view.x = cx - (cx - view.x) * (k / view.k);
  view.y = cy - (cy - view.y) * (k / view.k);
  view.k = k;
  apply();
}
function fit(user = true) {
  if (!D || !D.work) return;
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  for (const n of D.work.nodes) {
    const c = cards.get(n.id);
    if (!c || !n._p) continue;
    x0 = Math.min(x0, n._p[0]); y0 = Math.min(y0, n._p[1]);
    x1 = Math.max(x1, n._p[0] + c.offsetWidth); y1 = Math.max(y1, n._p[1] + c.offsetHeight);
  }
  for (const c of $("world").querySelectorAll(".planning, .writing")) { x1 = Math.max(x1, COL.answer + 300); }
  if (!isFinite(x0)) return;
  const r = $("canvas").getBoundingClientRect();
  const pad = 60;
  const k = Math.min(1.1, Math.max(0.6, Math.min((r.width - pad * 2) / (x1 - x0), (r.height - pad * 2 - 90) / (y1 - y0))));
  view.k = k;
  view.x = Math.max(pad, (r.width - (x1 - x0) * k) / 2) - x0 * k;
  view.y = Math.max(pad, (r.height - 90 - (y1 - y0) * k) / 2) - y0 * k;
  if (user) view.user = false;
  $("world").classList.add("smooth");
  apply();
  setTimeout(() => $("world").classList.remove("smooth"), 300);
}

(() => {
  const cv = $("canvas");
  let pan = null;
  cv.addEventListener("pointerdown", (e) => {
    if (e.target.closest(".card")) return;
    pan = { x: e.clientX - view.x, y: e.clientY - view.y };
    cv.setPointerCapture(e.pointerId);
    cv.classList.add("panning");
  });
  cv.addEventListener("pointermove", (e) => {
    if (!pan) return;
    view.x = e.clientX - pan.x; view.y = e.clientY - pan.y; view.user = true;
    apply();
  });
  const end = () => { pan = null; cv.classList.remove("panning"); };
  cv.addEventListener("pointerup", end);
  cv.addEventListener("pointercancel", end);
  cv.addEventListener("wheel", (e) => {
    e.preventDefault();
    const r = cv.getBoundingClientRect();
    view.user = true;
    if (e.ctrlKey || e.metaKey) zoomAt(view.k * Math.exp(-e.deltaY * 0.0022), e.clientX - r.left, e.clientY - r.top);
    else { view.x -= e.deltaX; view.y -= e.deltaY; apply(); }
  }, { passive: false });
  $("z-in").onclick = () => { view.user = true; const r = cv.getBoundingClientRect(); zoomAt(view.k * 1.2, r.width / 2, r.height / 2); };
  $("z-out").onclick = () => { view.user = true; const r = cv.getBoundingClientRect(); zoomAt(view.k / 1.2, r.width / 2, r.height / 2); };
  $("z-fit").onclick = () => fit(true);
})();

function dragCard(c, handle, work, n) {
  let d = null;
  handle.addEventListener("pointerdown", (e) => {
    if (e.button !== 0 || e.target.closest("button, input, a")) return;
    d = { x: e.clientX, y: e.clientY, p: n._p ? [...n._p] : [0, 0], moved: false };
    handle.setPointerCapture(e.pointerId);
  });
  handle.addEventListener("pointermove", (e) => {
    if (!d) return;
    const dx = (e.clientX - d.x) / view.k, dy = (e.clientY - d.y) / view.k;
    if (!d.moved && Math.hypot(dx, dy) < 4) return;
    d.moved = true;
    c.classList.add("dragging");
    n.pos = [d.p[0] + dx, d.p[1] + dy];
    layout(work);
  });
  handle.addEventListener("pointerup", () => {
    if (!d) return;
    c.classList.remove("dragging");
    if (d.moved) {
      c.dataset.dragged = "1";
      setTimeout(() => delete c.dataset.dragged, 50);
      api("work_move", { work: work.id, node: n.id, x: n.pos[0], y: n.pos[1] });
    }
    d = null;
  });
}

// ---------------------------------------------------------------- composer

const EXAMPLES = [
  ["compass", "Plan a 3-day trip to Lisbon in May: where to stay, what to see, rough budget"],
  ["scales", "Compare three uptime monitors for a small team: features, pricing, self-hosting"],
  ["chart-bar", "Research the best note-taking apps for students and pick one"],
  ["lightbulb", "Find five ideas for a weekend side project with Rust and summarize each"],
];
$("examples").replaceChildren(...EXAMPLES.map(([i, t]) => {
  const b = el("button", "ex");
  b.append(ic(i, "sm"), el("span", "", t));
  b.onclick = () => { $("goal").value = t; autosize(); $("goal").focus(); };
  return b;
}));
function autosize() { const g = $("goal"); g.style.height = "auto"; g.style.height = Math.min(160, g.scrollHeight) + "px"; }
$("goal").addEventListener("input", autosize);
$("goal").addEventListener("keydown", (e) => { if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); $("composer").requestSubmit(); } });
$("composer").addEventListener("submit", (e) => {
  e.preventDefault();
  const t = $("goal").value.trim();
  if (!t) return;
  api("work_start", { text: t, skill: $("skill").value });
  $("goal").value = "";
  autosize();
});
$("new").onclick = () => { api("work_select", { work: 0 }); setTimeout(() => $("goal").focus(), 50); };
$("stop").onclick = () => D && D.work && api("work_stop", { work: D.work.id });
$("del").onclick = () => {
  const b = $("del");
  if (b.dataset.armed) { api("work_delete", { work: D.work.id }); delete b.dataset.armed; b.classList.remove("armed"); }
  else { b.dataset.armed = "1"; b.classList.add("armed"); b.title = "Click again to delete"; setTimeout(() => { delete b.dataset.armed; b.classList.remove("armed"); }, 3000); }
};
$("close").onclick = () => dsurfClosePage(api);
document.addEventListener("keydown", (e) => { if (e.key === "Escape" && document.activeElement !== $("goal")) dsurfClosePage(api, true); });

let toastTimer = null;
function toast(t) {
  $("toast").replaceChildren(ic("check-circle", "sm"), el("span", "", t));
  $("toast").hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { $("toast").hidden = true; }, 2000);
}

// ------------------------------------------------------------ skills
let skillsDraft = [];
function renderSkillPick() {
  const sel = $("skill");
  const keep = sel.value;
  sel.replaceChildren();
  const opt = (v, t) => { const o = el("option", "", t); o.value = v; return o; };
  sel.append(opt("", "No method"));
  for (const s of (D && D.skills) || []) sel.append(opt(s.name, s.name));
  sel.append(opt("__edit", "Edit skills…"));
  sel.value = [...sel.options].some((o) => o.value === keep) && keep !== "__edit" ? keep : "";
}
function renderSkillRows() {
  $("sk-list").replaceChildren(...skillsDraft.map((s, i) => {
    const row = el("div", "sk-row");
    const top = el("div", "top");
    const name = el("input"); name.value = s.name; name.placeholder = "Name, e.g. Compare options"; name.maxLength = 60;
    name.oninput = () => { s.name = name.value; };
    const del = el("button", "btn small", "Remove"); del.type = "button";
    del.onclick = () => { skillsDraft.splice(i, 1); renderSkillRows(); };
    top.append(name, del);
    const text = el("textarea"); text.value = s.text; text.maxLength = 2000;
    text.placeholder = "The method: what to check, and what the result should look like.";
    text.oninput = () => { s.text = text.value; };
    row.append(top, text);
    return row;
  }));
}
$("skill").onchange = () => {
  if ($("skill").value !== "__edit") return;
  $("skill").value = "";
  skillsDraft = ((D && D.skills) || []).map((s) => ({ ...s }));
  renderSkillRows();
  $("skills-dlg").hidden = false;
};
$("sk-add").onclick = () => { skillsDraft.push({ name: "", text: "" }); renderSkillRows(); const n = $("sk-list").querySelectorAll("input"); if (n.length) n[n.length - 1].focus(); };
$("sk-cancel").onclick = () => { $("skills-dlg").hidden = true; };
$("sk-save").onclick = () => {
  api("work_skills_save", { skills: skillsDraft.filter((s) => s.name.trim() && s.text.trim()) });
  $("skills-dlg").hidden = true;
};

window.dsurf = {
  update(state) { dsurfTheme.apply(state); },
  works(data) {
    D = data;
    renderSkillPick();
    renderRail();
    renderWork();
    const note = $("note");
    note.hidden = !!D.model;
    note.textContent = D.dcode
      ? "With dcode-ai as the engine, Work runs one helper and keeps its answer. Choose Claude API in the agent panel (Ctrl+Shift+E) for parallel helpers and a written-up result."
      : "Work needs a model: add an Anthropic API key, or pick dcode-ai, in the agent panel (Ctrl+Shift+E).";
  },
  toast,
};
addEventListener("resize", () => { if (D && D.work && !view.user) fit(false); });
apply();
api("work_ready");
