// dsurf sidebar (Svelte). The browser pushes its state with
// dsurf.update(state); the redraw is done at once (flushSync) so its
// cost can be measured, and moved rows glide to their new place.
import { flushSync, mount } from "svelte";
import App from "./App.svelte";
import { api } from "../lib/bridge";
import { curSpace, domainOf, keepPicked, openThemePicker, sd, toast, type Json } from "./state.svelte";

mount(App, { target: document.body });
const props = { get lists() { return (document.getElementById("lists") as HTMLDivElement | null) || undefined; } };

const reduced = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
let rendered = false, lastSpace: number | null = null, lastSpaceIndex = 0, lastWindowBg: string | null = null;

// Compact mode: flash the sidebar briefly when the active tab changes.
let flashTab: number | null = null, flashTimer = 0;
function compactFlash(S: Json) {
  const changed = flashTab !== null && S.active !== flashTab;
  flashTab = S.active;
  if (!changed || !S.compact || S.peeking || (S.prefs || {}).compact_flash === false) return;
  api("peek");
  clearTimeout(flashTimer);
  flashTimer = window.setTimeout(() => { if (!document.querySelector("#side:hover")) api("end_peek"); }, 1300);
}

// Zen-style download animation: a dot arcs from the page edge into the
// downloads list when a download starts.
const seenDownloads = new Set<number>();
let downloadsPrimed = false;
function animateDownloads(S: Json) {
  const list: Json[] = S.downloads || [];
  const fresh = list.filter((d) => !seenDownloads.has(d.id));
  for (const d of list) seenDownloads.add(d.id);
  if (!downloadsPrimed) { downloadsPrimed = true; return; }
  if (!fresh.length || (S.prefs || {}).download_animation === false) return;
  const box = document.getElementById("downloads")!;
  const target = box.getBoundingClientRect();
  const sx = S.sidebar_right ? 0 : innerWidth, sy = innerHeight * 0.3;
  const tx = target.left + 24, ty = target.top + 12;
  const dot = document.createElement("div");
  dot.className = "dl-fly";
  document.body.append(dot);
  const start = performance.now(), dur = 700;
  const step = (now: number) => {
    const t = Math.min(1, (now - start) / dur);
    const e = 1 - Math.pow(1 - t, 3);
    const x = sx + (tx - sx) * e;
    const y = sy + (ty - sy) * e - Math.sin(Math.PI * e) * 120;
    dot.style.transform = `translate(${x}px, ${y}px) scale(${1 - 0.4 * e})`;
    if (t < 1) requestAnimationFrame(step);
    else { dot.remove(); box.classList.remove("pulse"); void box.offsetWidth; box.classList.add("pulse"); }
  };
  dot.style.left = "0px";
  dot.style.top = "0px";
  requestAnimationFrame(step);
}

// Closed tab rows fold away: the row Svelte took out is put back where it
// was, animated (app.css .leave) and removed (by a timer too, as hidden
// windows get no animation frames).
type Spot = { node: Element; box: Element; next: Element | null };
function spots(): Spot[] {
  const out: Spot[] = [];
  const lists = props.lists;
  if (lists) for (const box of lists.querySelectorAll("#pinned, #tabs")) for (const c of box.children) if ((c as HTMLElement).dataset.id && !c.classList.contains("leave")) out.push({ node: c, box, next: c.nextElementSibling });
  return out;
}
function leaving(before: Spot[]) {
  for (const { node, box, next } of before) {
    if (node.isConnected) continue;
    box.insertBefore(node, next && next.parentNode === box ? next : null);
    node.classList.remove("enter", "active", "drop-before", "drop-into");
    node.classList.add("leave");
    const gone = () => node.remove();
    node.addEventListener("animationend", gone, { once: true });
    setTimeout(gone, 400);
  }
}

// Rows of the tab lists and where they are, so moved rows can glide.
function rows(): Map<Element, number> {
  const m = new Map<Element, number>();
  const lists = props.lists;
  if (lists) for (const box of lists.querySelectorAll("#pinned, #tabs")) for (const c of box.children) if (!c.classList.contains("leave")) m.set(c, c.getBoundingClientRect().top);
  return m;
}
function flip(before: Map<Element, number>) {
  if (!before.size || reduced()) return;
  for (const [n, top] of before) {
    if (!n.isConnected || n.classList.contains("leave")) continue;
    const dy = top - n.getBoundingClientRect().top;
    if (Math.abs(dy) < 1) continue;
    n.animate([{ transform: `translateY(${dy}px)` }, { transform: "none" }], { duration: 260, easing: "cubic-bezier(.2,.8,.2,1)" });
  }
}
// The selected tab's pill slides from the old row to the new one.
function pillStart() {
  const r = props.lists?.querySelector(".tab.active") as HTMLElement | null;
  return r && sd.animate ? { id: r.dataset.id, rect: r.getBoundingClientRect() } : null;
}
function pillGlide(from: { id?: string; rect: DOMRect } | null) {
  const lists = props.lists;
  const to = lists?.querySelector(".tab.active") as HTMLElement | null;
  if (!lists || !from || !to || to.dataset.id === from.id || reduced()) return;
  const lr = lists.getBoundingClientRect();
  const nr = to.getBoundingClientRect();
  if (!nr.height || !from.rect.height) return;
  const place = (r: DOMRect) => ({ top: `${r.top - lr.top + lists.scrollTop}px`, left: `${r.left - lr.left}px`, width: `${r.width}px`, height: `${r.height}px` });
  const g = document.createElement("div");
  g.className = "pill-ghost";
  g.style.borderRadius = getComputedStyle(to).borderRadius;
  Object.assign(g.style, place(nr));
  lists.prepend(g);
  to.classList.add("pill-in");
  const done = () => { g.remove(); to.classList.remove("pill-in"); };
  // Longer trips take a little longer; the curve lands with a trace of give.
  const time = 240 + Math.min(Math.abs(nr.top - from.rect.top), 400) * 0.1;
  const snap = getComputedStyle(document.documentElement).getPropertyValue("--snap").trim() || "cubic-bezier(.2,.8,.2,1)";
  g.animate([place(from.rect), place(nr)], { duration: time, easing: snap }).onfinish = done;
  setTimeout(done, 600);
}

// The newest state: a space-switch transition applies it once the old look
// is captured, by which time a newer state may have come.
let latest: Json = null;
function update(S: Json) {
  latest = S;
  dsurfTheme.apply(S);
  if (S.private) document.documentElement.dataset.theme = "dark";
  // The window around the page card takes the space colour too.
  if (dsurfTheme.solidBg && dsurfTheme.solidBg !== lastWindowBg) {
    lastWindowBg = dsurfTheme.solidBg;
    api("window_bg", { color: lastWindowBg });
  }
  compactFlash(S);
  // Space switch: slide the lists in from the side we moved towards.
  const ws = curSpace(S);
  const spaceIndex = S.workspaces.indexOf(ws);
  const switched = rendered && lastSpace !== ws.id;
  sd.animate = rendered && !switched;
  const before = sd.animate ? rows() : new Map();
  const was = sd.animate ? spots() : [];
  const pill = pillStart();
  // Space switch: the old list slides out as the new one slides in, and
  // the space colours cross-fade (View Transitions; falls back to a slide).
  const vt = (document as any).startViewTransition;
  const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
  if (switched && vt && !still && !document.hidden) {
    const root = document.documentElement;
    root.dataset.vt = spaceIndex > lastSpaceIndex ? "r" : "l";
    const t = vt.call(document, () => { sd.S = latest; flushSync(); });
    t.finished.finally(() => { delete root.dataset.vt; });
  } else {
    sd.S = S;
    flushSync();
    if (switched && props.lists) {
      const l = props.lists;
      l.classList.remove("slide-l", "slide-r");
      void l.offsetWidth;
      l.classList.add(spaceIndex > lastSpaceIndex ? "slide-r" : "slide-l");
      setTimeout(() => l.classList.remove("slide-l", "slide-r"), 320);
    }
  }
  keepPicked(switched);
  lastSpace = ws.id;
  lastSpaceIndex = spaceIndex;
  leaving(was);
  flip(before);
  pillGlide(pill);
  animateDownloads(S);
  rendered = true;
  // The browser holds a tab switch until this draw is on screen.
  if (S.present) api("presented", { seq: S.present });
}

// A clicked tab is drawn current at once; the page follows.
sd.choose = (id: number) => {
  const S = sd.S;
  if (S && S.active !== id) {
    const pill = pillStart();
    sd.S = { ...S, active: id };
    flushSync();
    pillGlide(pill);
  }
  api("activate", { tab: id, drawn: true });
};

// Hover a tab for a moment: a card with its last snapshot, title and site.
let pvTimer = 0, pvRow: HTMLElement | null = null;
function pvHide() {
  clearTimeout(pvTimer); pvTimer = 0;
  if (pvRow && pvRow.dataset.tip && !pvRow.title) pvRow.title = pvRow.dataset.tip;
  pvRow = null;
  sd.previewOn = false;
}
document.addEventListener("mouseover", (e) => {
  const r = (e.target as Element).closest?.(".tab[data-id]") as HTMLElement | null;
  if (r === pvRow) return;
  pvHide();
  if (!r || r.classList.contains("active") || document.body.classList.contains("resizing")) return;
  pvRow = r;
  pvTimer = window.setTimeout(() => api("tab_preview", { tab: Number(r.dataset.id) }), 600);
});
document.addEventListener("mouseleave", pvHide);
document.addEventListener("pointerdown", pvHide, true);
function preview(id: number, src: string) {
  const row = pvRow;
  if (!row || Number(row.dataset.id) !== id) return;
  // The row's tooltip holds "title\nurl"; the card replaces it.
  const tip = (row.dataset.tip = row.title || row.dataset.tip || "").split("\n");
  row.removeAttribute("title");
  const rect = row.getBoundingClientRect();
  const h = 170;
  sd.preview = { src, title: tip[0] || "", host: domainOf(tip[1] || ""), top: Math.max(8, Math.min(innerHeight - h - 8, rect.bottom + 4)) };
  flushSync();
  requestAnimationFrame(() => (sd.previewOn = true));
}

window.dsurf = {
  calendar(data: Json) { sd.cals = data.calendars || []; },
  icons(more: Record<string, string>) { sd.icons = { ...sd.icons, ...more }; },
  preview,
  update(state: Json) {
    const t0 = performance.now();
    update(state);
    // Profiling (DSURF_PROF): how long the sidebar takes to redraw.
    if (state.prof) requestAnimationFrame(() => api("prof", { what: "js:render", ms: performance.now() - t0 }));
  },
  toast,
  find() { sd.findOpen = true; sd.findFocus++; },
  doorbell(client: string, exe: string) { sd.doorbell = { client, exe }; },
  themePicker() { openThemePicker(); },
};
setInterval(() => { sd.clock++; meetingSoon(); dayOver(); }, 30e3);

// At the hour picked in Settings: offer the day's summary, once a day.
function dayOver() {
  const hour = sd.S?.prefs?.day_summary_hour || 0, now = new Date(), day = now.toDateString();
  if (!hour || now.getHours() !== hour || localStorage.getItem("dsurf.dayTold") === day) return;
  if (sd.S?.prefs?.call_quiet && sd.S?.in_call) return;
  localStorage.setItem("dsurf.dayTold", day);
  toast("Your day is ready to look at", { label: "Show", cmd: "day_page", args: {}, stay: 60e3 });
}

// A meeting with a link starts in a few minutes: say so once, with Join.
const told = new Set<string>();
function meetingSoon() {
  const NOTICE = (sd.S?.prefs?.meeting_notice ?? 5) * 60e3;
  if (!NOTICE || !sd.cals.length || typeof dsurfCal === "undefined") return;
  const now = Date.now();
  for (const o of dsurfCal.between(sd.cals, now, now + NOTICE)) {
    const key = `${o.start}|${o.title}`;
    if (!o.link || o.allDay || o.free || told.has(key) || o.start < now || o.start > now + NOTICE) continue;
    told.add(key);
    const min = Math.max(1, Math.round((o.start - now) / 60e3));
    toast(`${o.title} starts in ${min} min`, { label: "Join", cmd: "meeting_join", args: dsurfCal.join(o), stay: 60e3 });
    return;
  }
}
api("ready");
api("calendar_get");
