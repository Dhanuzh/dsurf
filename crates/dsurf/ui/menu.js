// dsurf's glass right-click menu for pages: Chromium's own items (Back,
// Reload, Copy, Save image, Inspect…) and dsurf's, drawn here so it can be
// glass. Picking sends the item's command back; Esc or clicking away closes.
"use strict";

const W = new URLSearchParams(location.search).get("w");
const $ = (id) => document.getElementById(id);
let ID = 0, root = [], stack = [], sel = -1, done = true, opened = 0;

function api(cmd, args = {}) {
  fetch(`/api?w=${W}&c=${encodeURIComponent(JSON.stringify({ cmd, ...args }))}`).catch(() => {});
}
function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}
const items = () => (stack.length ? stack[stack.length - 1].children : root);
const pickable = (it) => it.kind !== "separator" && it.enabled;

function finish(cmd) {
  if (done) return;
  done = true;
  if (cmd === undefined) api("menu_close", { id: ID });
  else api("menu_pick", { id: ID, item: cmd });
}
function choose(it) {
  if (!it || !pickable(it)) return;
  if (it.kind === "submenu") {
    stack.push(it);
    sel = -1;
    render(true);
    return;
  }
  finish(it.cmd);
}
function render(resize) {
  const box = $("m");
  box.replaceChildren();
  if (stack.length) {
    const b = el("button", "mi back");
    b.append(el("span", "tick", "‹"), el("span", "l", stack[stack.length - 1].label));
    b.onclick = () => { stack.pop(); sel = -1; render(true); };
    box.append(b, el("div", "sep"));
  }
  items().forEach((it, i) => {
    if (it.kind === "separator") { box.append(el("div", "sep")); return; }
    const b = el("button", "mi" + (i === sel ? " sel" : ""));
    b.setAttribute("role", "menuitem");
    if (!it.enabled) b.disabled = true;
    b.append(el("span", "tick", it.checked ? "✓" : ""), el("span", "l", it.label));
    if (it.keys) b.append(el("span", "k", it.keys));
    if (it.kind === "submenu") b.append(el("span", "arrow", "›"));
    b.onmouseenter = () => { sel = i; for (const x of box.querySelectorAll(".mi.sel")) x.classList.remove("sel"); b.classList.add("sel"); };
    b.onclick = () => choose(it);
    box.append(b);
  });
  // Fit the window to what is drawn.
  if (resize) {
    const last = box.lastElementChild;
    const h = Math.ceil((last ? last.getBoundingClientRect().bottom + box.scrollTop : 0) + 10);
    if (Math.abs(h - innerHeight) > 1) api("menu_resize", { w: innerWidth, h });
  }
}
function move(d) {
  const list = items();
  if (!list.some(pickable)) return;
  let i = sel;
  do { i = (i + d + list.length) % list.length; } while (!pickable(list[i]));
  sel = i;
  render(false);
}
document.addEventListener("keydown", (e) => {
  if (e.key === "ArrowDown") { e.preventDefault(); move(1); }
  else if (e.key === "ArrowUp") { e.preventDefault(); move(-1); }
  else if (e.key === "ArrowRight" && sel >= 0 && items()[sel].kind === "submenu") choose(items()[sel]);
  else if (e.key === "ArrowLeft" && stack.length) { stack.pop(); sel = -1; render(true); }
  else if (e.key === "Enter" && sel >= 0) { e.preventDefault(); choose(items()[sel]); }
  else if (e.key === "Escape") { e.preventDefault(); finish(); }
});
// Clicking away closes it (not the focus settling just after it opens).
addEventListener("blur", () => { if (Date.now() - opened > 400) finish(); });
document.addEventListener("contextmenu", (e) => e.preventDefault());

window.dsurf = {
  update(state) { window.dsurfTheme && dsurfTheme.apply(state); },
  menu(id, list) {
    if (!done) finish();
    ID = id;
    root = Array.isArray(list) ? list : [];
    stack = [];
    sel = -1;
    done = false;
    opened = Date.now();
    render(true);
  },
};
api("menu_ready");
