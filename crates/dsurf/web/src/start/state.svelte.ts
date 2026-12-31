// What the Start page shows. dsurf fills D (dsurf.start) and S
// (dsurf.update); the layout, background and tiles live in localStorage.
import { loadJson } from "../lib/util";

// eslint-disable-next-line @typescript-eslint/no-explicit-any
export type Json = any;

export const WIDGETS: Record<string, string> = { today: "Today", notes: "Notes", recent: "Recent", focus: "Focus & Work" };

export type Layout = { order: string[]; hidden: string[]; tiles: boolean; style: "sky" | "dashboard" };
export type Bg = { kind: string; dim: number; image?: string };
export type Tiles = { pinned: { url: string; title: string }[]; hidden: string[] };

function readLayout(): Layout {
  const l = loadJson<Partial<Layout>>("dsurf.start.layout");
  const order = (l && Array.isArray(l.order) ? l.order : []).filter((k) => k in WIDGETS);
  for (const k of Object.keys(WIDGETS)) if (!order.includes(k)) order.push(k);
  return {
    order,
    hidden: (l && Array.isArray(l.hidden) ? l.hidden : []).filter((k) => k in WIDGETS),
    tiles: !(l && l.tiles === false),
    // The dashboard by default; "Calm" (only the time and three chips) is
    // a choice under Customize.
    style: l && l.style === "sky" ? "sky" : "dashboard",
  };
}
function readBg(): Bg {
  return { kind: "sky", dim: 0.35, ...(loadJson<Partial<Bg>>("dsurf.start.bg") || {}) };
}
function readTiles(): Tiles {
  return { pinned: [], hidden: [], ...(loadJson<Partial<Tiles>>("dsurf.start.tiles") || {}) };
}

class Start {
  /** Start page data (dsurf.start). */
  D = $state.raw(null as Json);
  /** The quick note dsurf could not save. */
  lostNote = $state.raw<{ text: string } | null>(null);
  /** Live browser state (dsurf.update). */
  S = $state.raw(null as Json);
  layout = $state.raw(readLayout());
  bg = $state.raw(readBg());
  tiles = $state.raw(readTiles());
  customOpen = $state(false);
  /** Ticks every 15 s so the clock and "late" marks move on. */
  now = $state(new Date());
}
export const st = new Start();

/** The layout, background and tiles as saved (another page changed them). */
export function rereadChoices(): void {
  st.layout = readLayout();
  st.bg = readBg();
  st.tiles = readTiles();
}
export function saveLayout(l: Layout): void {
  localStorage.setItem("dsurf.start.layout", JSON.stringify(l));
  st.layout = l;
}
export function resetLayout(): void {
  localStorage.removeItem("dsurf.start.layout");
  localStorage.removeItem("dsurf.start.bg");
  st.layout = readLayout();
  st.bg = readBg();
}
export function saveBg(b: Bg): void {
  try { localStorage.setItem("dsurf.start.bg", JSON.stringify(b)); }
  catch { alert("That picture is too large to keep. Try a smaller one."); return; }
  st.bg = b;
}
export function saveTiles(t: Tiles): void {
  try { localStorage.setItem("dsurf.start.tiles", JSON.stringify(t)); } catch { /* full */ }
  st.tiles = t;
}
export function readTilesNow(): Tiles { return readTiles(); }

/** In a New tab the page takes the tab's place. */
export const IN_TAB = new URLSearchParams(location.search).get("tab") === "1";

/** Every tab in the window state (folders included). */
export function allTabs(): Json[] {
  const S = st.S;
  if (!S) return [];
  const tabs = [...(S.essentials || [])];
  for (const w of S.workspaces || []) tabs.push(...(w.pinned || []), ...(w.folders || []).flatMap((f: Json) => f.tabs || []), ...(w.tabs || []));
  return tabs.filter(Boolean);
}

/** Hooks the search box gives to dsurf's callbacks. */
export const searchHooks = {
  barMove: (_step: number) => {},
  webSuggest: (_q: string, _list: unknown) => {},
  startSuggest: (_q: string, _hits: unknown, _marks: unknown) => {},
};
