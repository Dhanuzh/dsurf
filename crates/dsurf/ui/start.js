// dsurf Start page: shown for a new tab (Settings › Look and Feel).
"use strict";

const W = new URLSearchParams(location.search).get("w");
const $ = (id) => document.getElementById(id);
const ic = (n, c) => dsurfIcons.ic(n, c);
let D = null;

function api(cmd, args = {}) {
  fetch(`/api?w=${W}&c=${encodeURIComponent(JSON.stringify({ cmd, ...args }))}`).catch(() => {});
}
function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}
function host(u) { try { return new URL(u).hostname.replace(/^www\./, ""); } catch { return ""; } }

function clock() {
  const now = new Date();
  $("clock").textContent = now.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });
  const h = now.getHours();
  const part = h < 5 ? "Good night" : h < 12 ? "Good morning" : h < 18 ? "Good afternoon" : "Good evening";
  $("greet").textContent = `${part} · ${now.toLocaleDateString(undefined, { weekday: "long", month: "long", day: "numeric" })}`;
}
clock();
setInterval(clock, 1000 * 15);

$("search").onsubmit = (e) => {
  e.preventDefault();
  const t = $("q").value.trim();
  if (!t) return;
  api("navigate", { text: t, new_tab: true });
  api("dock_close");
};

function render() {
  if (!D) return;
  $("tiles").replaceChildren(...D.top.map((s) => {
    const a = el("button", "tile");
    const f = el("span", "tfav");
    const img = el("img");
    img.alt = "";
    img.src = new URL(s.url).origin + "/favicon.ico";
    img.onerror = () => { img.remove(); f.textContent = (host(s.url)[0] || "•").toUpperCase(); };
    f.append(img);
    a.append(f, el("span", "tn", host(s.url)));
    a.title = s.title;
    a.onclick = () => { api("navigate", { text: s.url, new_tab: true }); api("dock_close"); };
    return a;
  }));
  // Today
  const now = Math.floor(Date.now() / 1000);
  const end = Math.floor(new Date(new Date().setHours(23, 59, 59)).getTime() / 1000);
  const today = D.tasks.filter((t) => t.due && t.due <= end).sort((a, b) => a.due - b.due);
  const head = el("div", "sh");
  head.append(ic("check-square", "sm"), el("span", "", "Today"), el("span", "grow"));
  const open = el("button", "link-btn", "All tasks");
  open.onclick = () => api("open_hub", { pane: "tasks" });
  head.append(open);
  const box = [head];
  const add = el("form", "start-add");
  const inp = el("input", "input");
  inp.placeholder = "Add a task… e.g. send report at 4pm";
  add.append(inp);
  add.onsubmit = (e) => {
    e.preventDefault();
    if (!inp.value.trim()) return;
    const r = dsurfWhen.parse(inp.value);
    api("task_add", { text: r.text, due: r.due || Math.floor(new Date(new Date().setHours(18, 0, 0, 0)).getTime() / 1000) });
    inp.value = "";
    setTimeout(() => api("start_ready"), 150);
  };
  box.push(add);
  if (!today.length) box.push(el("div", "muted", "Nothing due today."));
  for (const t of today.slice(0, 7)) {
    const r = el("label", "stask" + (t.due < now ? " late" : ""));
    const cb = el("input");
    cb.type = "checkbox";
    cb.onchange = () => { api("task_toggle", { id: t.id }); r.classList.add("done"); };
    r.append(cb, el("span", "t", t.text), el("span", "d", dsurfWhen.label(t.due)));
    box.push(r);
  }
  $("today").replaceChildren(...box);
  // Side: focus + recent work
  const side = [];
  const fh = el("div", "sh");
  fh.append(ic("timer", "sm"), el("span", "", "Focus"));
  side.push(fh);
  if (D.focus.until > now) {
    side.push(el("div", "big-line", `Until ${new Date(D.focus.until * 1000).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" })}`));
  } else {
    const row = el("div", "focus-presets");
    for (const m of [25, 50]) {
      const b = el("button", "btn", `${m} min`);
      b.onclick = () => { api("focus_start", { minutes: m, sites: D.focus.sites }); setTimeout(() => api("start_ready"), 150); };
      row.append(b);
    }
    side.push(row);
  }
  if (D.time) side.push(el("div", "muted", `${Math.round(D.time / 60)} min on the web today`));
  const wh = el("div", "sh");
  wh.append(ic("tree-structure", "sm"), el("span", "", "Work"), el("span", "grow"));
  const nw = el("button", "link-btn", "New");
  nw.onclick = () => api("open_work");
  wh.append(nw);
  side.push(wh);
  if (!D.works.length) side.push(el("div", "muted", "Describe an outcome and helpers work on it."));
  for (const w of D.works) {
    const b = el("button", "swork");
    b.append(el("span", "dot " + w.status), el("span", "", w.title));
    b.onclick = () => { api("open_work"); setTimeout(() => api("work_select", { work: w.id }), 200); };
    side.push(b);
  }
  $("side").replaceChildren(...side);
}

$("close").onclick = () => api("dock_close");
document.addEventListener("keydown", (e) => { if (e.key === "Escape") api("dock_close"); });
window.dsurf = {
  update(state) { dsurfTheme.apply(state); },
  start(d) { D = d; render(); },
};
setTimeout(() => $("q").focus(), 50);
api("start_ready");
