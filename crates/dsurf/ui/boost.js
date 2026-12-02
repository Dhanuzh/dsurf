// dsurf Boost editor: per-site colour tint, filters, dark mode, font,
// size, case, zap and custom CSS. Edits apply live.
"use strict";

const W = new URLSearchParams(location.search).get("w");
const $ = (id) => document.getElementById(id);
let host = null;
let B = null; // boost being edited
let sendTimer = null;

function api(cmd, args = {}) {
  const c = encodeURIComponent(JSON.stringify({ cmd, ...args }));
  fetch(`/api?w=${W}&c=${c}`).catch(() => {});
}
const DEFAULT = { enabled: true, color: false, hue: 250, strength: 0.5, brightness: 0.5, saturation: 0.5, contrast: 0.5,
  smart_invert: false, font: "", size: 100, case: "none", css: "" };

function send() {
  if (!host || !B) return;
  clearTimeout(sendTimer);
  sendTimer = setTimeout(() => api("boost_set", { host, boost: B }), 70);
}

function fill(i) {
  i.style.setProperty("--fill", ((i.value - i.min) / (i.max - i.min)) * 100 + "%");
}

function draw() {
  const none = !host;
  $("none").hidden = !none;
  $("editor").hidden = none;
  $("enabled").disabled = none;
  $("host").textContent = none ? "Boost" : host;
  if (none || !B) return;
  $("enabled").checked = B.enabled;
  $("color").checked = B.color;
  $("wheel").classList.toggle("off", !B.color);
  const rad = (B.hue - 90) * Math.PI / 180;
  const d = B.strength;
  $("wdot").style.left = 50 + Math.cos(rad) * d * 50 + "%";
  $("wdot").style.top = 50 + Math.sin(rad) * d * 50 + "%";
  $("wdot").style.background = `hsl(${B.hue} 85% ${70 - d * 20}%)`;
  for (const k of ["brightness", "saturation", "contrast"]) {
    const i = $(k);
    i.value = Math.round(B[k] * 100);
    fill(i);
    const delta = Math.round((B[k] - 0.5) * 200);
    $(k + "-v").textContent = (delta > 0 ? "+" : "") + delta;
  }
  $("invert").checked = B.smart_invert;
  $("font").value = B.font;
  $("size").value = B.size;
  fill($("size"));
  $("size-v").textContent = B.size + "%";
  for (const b of $("case").children) b.setAttribute("aria-pressed", String(b.dataset.v === B.case));
  if (document.activeElement !== $("css")) $("css").value = B.css;
}

function wheelPoint(e) {
  const r = $("wheel").getBoundingClientRect();
  const x = (e.clientX - r.left) / r.width * 2 - 1, y = (e.clientY - r.top) / r.height * 2 - 1;
  return { hue: (Math.atan2(y, x) * 180 / Math.PI + 90 + 360) % 360, strength: Math.min(1, Math.hypot(x, y)) };
}
let dragging = false;
$("wheel").addEventListener("pointerdown", (e) => {
  if (!B) return;
  dragging = true;
  $("wheel").setPointerCapture(e.pointerId);
  Object.assign(B, wheelPoint(e), { color: true });
  draw();
  send();
});
$("wheel").addEventListener("pointermove", (e) => {
  if (!dragging || !B) return;
  Object.assign(B, wheelPoint(e));
  draw();
  send();
});
$("wheel").addEventListener("pointerup", () => { dragging = false; });

$("enabled").onchange = (e) => { B.enabled = e.target.checked; draw(); send(); };
$("color").onchange = (e) => { B.color = e.target.checked; draw(); send(); };
for (const k of ["brightness", "saturation", "contrast"]) {
  $(k).oninput = (e) => { B[k] = e.target.value / 100; draw(); send(); };
}
$("invert").onchange = (e) => { B.smart_invert = e.target.checked; send(); };
$("font").onchange = (e) => { B.font = e.target.value; send(); };
$("size").oninput = (e) => { B.size = Number(e.target.value); draw(); send(); };
for (const b of $("case").children) b.onclick = () => { B.case = b.dataset.v; draw(); send(); };
$("zap").onclick = () => api("zap");
$("code-toggle").onclick = () => {
  const t = $("css");
  t.hidden = !t.hidden;
  $("code-toggle").textContent = t.hidden ? "Show" : "Hide";
  if (!t.hidden) t.focus();
};
$("css").oninput = (e) => { B.css = e.target.value; send(); };
$("shuffle").onclick = () => {
  Object.assign(B, { color: true, hue: Math.round(Math.random() * 360), strength: 0.3 + Math.random() * 0.6,
    saturation: 0.4 + Math.random() * 0.4, contrast: 0.45 + Math.random() * 0.2 });
  draw();
  send();
};
$("reset").onclick = () => { B = { ...DEFAULT, enabled: B.enabled }; draw(); send(); };
$("delete").onclick = (e) => {
  const b = e.target;
  if (!b.dataset.armed) { b.dataset.armed = "1"; b.textContent = "Click again to delete"; return; }
  delete b.dataset.armed;
  b.textContent = "Delete boost";
  api("boost_delete", { host });
};
$("close").onclick = () => api("dock_close");
document.addEventListener("keydown", (e) => { if (e.key === "Escape" && document.activeElement !== $("css")) api("dock_close"); });

let toastTimer = null;
let lastActive = null;
window.dsurf = {
  update(state) {
    dsurfTheme.apply(state);
    // Switched tab: load that site's boost.
    if (lastActive !== null && state.active !== lastActive) api("boost_ready");
    lastActive = state.active;
  },
  boost(data) {
    const fonts = $("font");
    if (fonts.options.length <= 1) {
      fonts.replaceChildren();
      const o = document.createElement("option");
      o.value = "";
      o.textContent = "Site's own font";
      fonts.append(o, ...data.fonts.map((f) => { const x = document.createElement("option"); x.value = f; x.textContent = f.split(",")[0]; return x; }));
    }
    host = data.host;
    B = { ...DEFAULT, ...(data.boost || {}) };
    if (B.font && ![...fonts.options].some((o) => o.value === B.font)) {
      const x = document.createElement("option");
      x.value = B.font; x.textContent = B.font.split(",")[0];
      fonts.append(x);
    }
    draw();
  },
  toast(t) {
    $("toast").textContent = t;
    $("toast").hidden = false;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => { $("toast").hidden = true; }, 2200);
  },
};
api("boost_ready");
