// dsurf Start page (Svelte): shown for a new tab (Settings › Look and Feel).
// dsurf sends the page's data through window.dsurf.start(data) and live
// state through dsurf.update(state); suggestions arrive through
// dsurf.startSuggest / dsurf.webSuggest.
import { mount } from "svelte";
import App from "./App.svelte";
import { rereadChoices, searchHooks, st, type Json } from "./state.svelte";
import { api } from "../lib/bridge";

window.dsurf = {
  // Ctrl+N / Ctrl+P while suggestions show (dsurf sends the keys here).
  barMove(step: number) { searchHooks.barMove(step); },
  update(state: Json) {
    dsurfTheme.apply(state);
    st.S = state;
    setOwnSites(state.prefs && state.prefs.site_searches);
  },
  start(d: Json) { st.D = d; st.now = new Date(); },
  // This page was drawn ahead of time and its tab opens now (a hidden page
  // skips its own entrance): a short rise, on every Start page not yet seen.
  tabShown() {
    if (document.visibilityState === "visible" || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    document.querySelector(".start")?.animate(
      [{ opacity: 0.4, transform: "translateY(6px)" }, { opacity: 1, transform: "none" }],
      { duration: 180, easing: "cubic-bezier(.2, .8, .2, 1)" },
    );
  },
  // The quick note was not saved: back into its field.
  noteFailed(d: Json) { if (d.note?.key === "start") st.lostNote = { text: String(d.note.text || "").trimEnd() }; },
  webSuggest(q: string, list: unknown) { searchHooks.webSuggest(q, list); },
  startSuggest(q: string, hits: unknown, marks: unknown) { searchHooks.startSuggest(q, hits, marks); },
};

// Another Start page changed the layout, the background or the tiles.
addEventListener("storage", (e) => { if (!e.key || e.key.startsWith("dsurf.start.")) rereadChoices(); });

mount(App, { target: document.body });
api("start_ready");
