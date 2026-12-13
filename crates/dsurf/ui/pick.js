// dsurf split picker: the empty side of a new split view lists the open
// tabs; a click (or Enter) puts one there, or what is typed opens there.
"use strict";

const W = new URLSearchParams(location.search).get("w");
const $ = (id) => document.getElementById(id);
let S = null, sel = 0, shown = [];

function api(cmd, args = {}) {
  fetch(`/api?w=${W}&c=${encodeURIComponent(JSON.stringify({ cmd, ...args }))}`).catch(() => {});
}
function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}
const host = (u) => { try { return new URL(u).hostname.replace(/^www\./, ""); } catch { return ""; } };
function tabs() {
  if (!S) return [];
  const out = [...(S.essentials || [])];
  for (const w of S.workspaces || []) {
    if (w.id !== S.current) continue;
    out.push(...(w.pinned || []), ...(w.tabs || []));
    for (const f of w.folders || []) out.push(...(f.tabs || []));
  }
  return out.filter((t) => t && t.url && !t.url.startsWith(location.origin) && !(S.split || []).includes(t.id));
}
function render() {
  const q = $("q").value.trim().toLowerCase();
  shown = tabs().filter((t) => !q || `${t.title || ""} ${t.url}`.toLowerCase().includes(q));
  if (sel >= shown.length) sel = 0;
  $("tabs").replaceChildren(...shown.map((t, i) => {
    const b = el("button", "pt" + (i === sel ? " sel" : ""));
    b.setAttribute("role", "option");
    const letter = () => { const p = el("span", "ph", (host(t.url) || "?")[0].toUpperCase()); return p; };
    if (t.favicon) { const img = el("img"); img.src = t.favicon; img.alt = ""; img.onerror = () => img.replaceWith(letter()); b.append(img); } else b.append(letter());
    b.append(el("span", "t", t.title || t.url), el("span", "h", host(t.url)));
    b.onclick = () => api("pick_tab", { tab: t.id });
    return b;
  }));
  if (!shown.length) $("tabs").append(el("p", "", q ? "No open tab matches: press Enter to open it here." : "No other tabs open: type an address or a search."));
}
$("q").addEventListener("input", () => { sel = 0; render(); });
$("q").addEventListener("keydown", (e) => {
  if (e.key === "ArrowDown" || e.key === "ArrowUp") {
    e.preventDefault();
    if (shown.length) { sel = (sel + (e.key === "ArrowDown" ? 1 : shown.length - 1)) % shown.length; render(); }
  } else if (e.key === "Enter") {
    e.preventDefault();
    // A matching tab wins; otherwise what was typed opens on this side.
    const q = $("q").value.trim();
    if (shown[sel]) api("pick_tab", { tab: shown[sel].id });
    else if (q) api("pick_url", { text: q });
  } else if (e.key === "Escape") {
    api("unsplit");
  }
});

window.dsurf = {
  update(state) { S = state; window.dsurfTheme && dsurfTheme.apply(state); render(); },
};
setTimeout(() => $("q").focus(), 50);
