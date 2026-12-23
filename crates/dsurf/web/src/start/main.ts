// dsurf Start page (Svelte): shown for a new tab (Settings › Look and Feel).
// dsurf sends the page's data through window.dsurf.start(data) and live
// state through dsurf.update(state); suggestions arrive through
// dsurf.startSuggest / dsurf.webSuggest.
import { mount } from "svelte";
import App from "./App.svelte";
import { searchHooks, st, type Json } from "./state.svelte";
import { api } from "../lib/bridge";

window.dsurf = {
  // Ctrl+N / Ctrl+P while suggestions show (dsurf sends the keys here).
  barMove(step: number) { searchHooks.barMove(step); },
  update(state: Json) {
    dsurfTheme.apply(state);
    st.S = state;
  },
  start(d: Json) { st.D = d; st.now = new Date(); },
  // The quick note was not saved: back into its field.
  noteFailed(d: Json) { if (d.note?.key === "start") st.lostNote = { text: String(d.note.text || "").trimEnd() }; },
  webSuggest(q: string, list: unknown) { searchHooks.webSuggest(q, list); },
  startSuggest(q: string, hits: unknown, marks: unknown) { searchHooks.startSuggest(q, hits, marks); },
};

mount(App, { target: document.body });
api("start_ready");
