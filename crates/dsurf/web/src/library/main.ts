// dsurf Library (Svelte). dsurf sends the data through
// window.dsurf.library(data) and live downloads through dsurf.downloads(list).
import { mount } from "svelte";
import App from "./App.svelte";
import { lib, type Json } from "./state.svelte";
import { api } from "../lib/bridge";

let toastTimer = 0;
window.dsurf = {
  update(state: Json) { dsurfTheme.apply(state); lib.aiOff = !!state.prefs?.ai_off; },
  recall(d: Json) { lib.found = d; if (d.open && lib.tab !== "all") { lib.tab = "all"; lib.switched++; } },
  library(data: Json) { lib.L = data; if (data.tab && data.tab !== lib.tab) { lib.tab = data.tab; lib.switched++; } },
  // Find in open tabs: null starts a new search, then one call per tab.
  tabHits(q: string, hit: Json) {
    if (!hit) { lib.hitsFor = q; lib.hits = []; } else if (q === lib.hitsFor) lib.hits = [...lib.hits.filter((h) => h.id !== hit.id), hit];
  },
  // Live download progress while the page is open.
  downloads(list: Json[]) { if (lib.L) lib.L = { ...lib.L, downloads: list }; },
  // Ctrl+J: open at a section (history, bookmarks, downloads…).
  section(id: string) { if (lib.tab === id) return; lib.tab = id; if (lib.L) lib.switched++; },
  toast(t: string) {
    lib.toast = t;
    clearTimeout(toastTimer);
    toastTimer = window.setTimeout(() => (lib.toast = ""), 2200);
  },
};
mount(App, { target: document.body });
api("library_ready");
api("recall_ready");
