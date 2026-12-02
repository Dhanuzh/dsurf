// dsurf bookmarks bar: a thin strip above the page that opens on hover.
"use strict";
const W = new URLSearchParams(location.search).get("w");
const $ = (id) => document.getElementById(id);
function api(cmd, args = {}) {
  fetch(`/api?w=${W}&c=${encodeURIComponent(JSON.stringify({ cmd, ...args }))}`).catch(() => {});
}
function host(u) { try { return new URL(u).hostname.replace(/^www\./, ""); } catch { return ""; } }
function item(n) {
  const b = document.createElement("button");
  b.className = "bm";
  b.title = n.folder ? n.title : `${n.title}\n${n.url}`;
  if (n.folder) b.append(dsurfIcons.ic("folder-simple"));
  else {
    let origin = "";
    try { const u = new URL(n.url); if (u.protocol === "https:") origin = u.origin; } catch {}
    const letter = () => { const s = document.createElement("span"); s.className = "letter"; s.textContent = (host(n.url)[0] || "•").toUpperCase(); return s; };
    if (origin) {
      const img = document.createElement("img");
      img.src = origin + "/favicon.ico";
      img.alt = "";
      img.onerror = () => img.replaceWith(letter());
      b.append(img);
    } else b.append(letter());
  }
  const t = document.createElement("span");
  t.textContent = n.title || host(n.url);
  b.append(t);
  b.onclick = (e) => n.folder ? api("bookmark_folder", { id: n.id }) : api("open_url", { url: n.url, new_tab: e.ctrlKey || e.metaKey });
  b.onauxclick = (e) => { if (e.button === 1 && !n.folder) api("open_url", { url: n.url, new_tab: true }); };
  return b;
}
// Items that do not fit move into the » overflow (listed in the command bar).
function fitItems() {
  const box = $("items");
  const kids = [...box.querySelectorAll(".bm")];
  for (const k of kids) k.classList.remove("hidden");
  $("more").hidden = true;
  const max = box.getBoundingClientRect().right;
  if (max <= 0) return;
  let overflow = false;
  for (const k of kids) {
    if (overflow || k.getBoundingClientRect().right > max - 2) { overflow = true; k.classList.add("hidden"); }
  }
  $("more").hidden = !overflow;
}
$("more").append(dsurfIcons.ic("caret-right"));
$("more").onclick = () => api("bookmark_folder", { id: 0 });
$("w-min").onclick = () => api("window_minimize");
$("w-max").onclick = () => api("window_maximize");
$("w-close").onclick = () => api("window_close");
$("bar").addEventListener("dblclick", (e) => { if (!e.target.closest("button")) api("window_maximize"); });

// Hover: open now, close a moment after the pointer leaves.
let closeTimer = null;
document.documentElement.addEventListener("mouseenter", () => { clearTimeout(closeTimer); api("topbar_hover", { on: true }); });
document.documentElement.addEventListener("mouseleave", () => {
  clearTimeout(closeTimer);
  closeTimer = setTimeout(() => api("topbar_hover", { on: false }), 450);
});
document.addEventListener("mousemove", () => { if (innerHeight < 20) api("topbar_hover", { on: true }); }, { passive: true });
function syncOpen() {
  document.body.classList.toggle("open", innerHeight >= 20);
  if (innerHeight >= 20) fitItems();
}
addEventListener("resize", syncOpen);

let lastFrame = null;
window.dsurf = {
  update(state) {
    dsurfTheme.apply(state);
    if (dsurfTheme.solidBg && dsurfTheme.solidBg !== lastFrame) {
      lastFrame = dsurfTheme.solidBg;
      document.documentElement.style.setProperty("--frame", lastFrame);
    }
  },
  bar(list) {
    const box = $("items");
    if (list.length) box.replaceChildren(...list.map(item));
    else {
      const h = document.createElement("span");
      h.className = "hint";
      h.textContent = "Bookmark pages with Ctrl+Shift+D and they show up here";
      box.replaceChildren(h);
    }
    api("bookmarks_bar_rendered", { n: Math.max(1, list.length) });
    requestAnimationFrame(syncOpen);
  },
};
syncOpen();
api("bookmarks_bar_ready");
