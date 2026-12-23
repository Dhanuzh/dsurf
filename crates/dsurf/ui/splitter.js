// dsurf split view handle: drag to resize the panes, double-click for equal.
"use strict";

const Q = new URLSearchParams(location.search);
const W = Q.get("w");
const I = Number(Q.get("i")) || 0;

function api(cmd, args = {}) {
  // Read to the end: an unread reply is never freed.
  fetch(`/api?w=${W}&c=${encodeURIComponent(JSON.stringify({ cmd, ...args }))}`).then((r) => r.text()).catch(() => {});
}

window.dsurfSplit = (stacked, bg) => {
  document.body.classList.toggle("v", !!stacked);
  if (bg) document.documentElement.style.background = document.body.style.background = bg;
};

let dragging = false;
let pending = null;
function flush() {
  if (pending) api("split_drag", { i: I, x: pending.x, y: pending.y });
  pending = null;
}
document.addEventListener("pointerdown", (e) => {
  if (e.button !== 0) return;
  dragging = true;
  document.body.setPointerCapture(e.pointerId);
  document.body.classList.add("drag");
  e.preventDefault();
});
document.addEventListener("pointermove", (e) => {
  if (!dragging) return;
  if (!pending) requestAnimationFrame(flush);
  pending = { x: e.screenX, y: e.screenY };
});
const end = (e) => {
  if (!dragging) return;
  dragging = false;
  document.body.classList.remove("drag");
  pending = { x: e.screenX, y: e.screenY };
  flush();
};
document.addEventListener("pointerup", end);
document.addEventListener("pointercancel", end);
document.addEventListener("dblclick", () => api("split_reset"));
api("split_ready");
