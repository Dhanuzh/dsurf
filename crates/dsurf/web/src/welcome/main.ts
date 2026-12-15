// dsurf first-run tour (Svelte). dsurf sends the tour's data through
// window.dsurf.welcome(data).
import { mount } from "svelte";
import App from "./App.svelte";
import { preview, wel, type Json } from "./state.svelte";
import { api } from "../lib/bridge";

window.dsurf = {
  update(state: unknown) { dsurfTheme.apply(state); if (wel.choice.color) preview(wel.choice.color); },
  welcome(d: Json) { wel.data = d; wel.choice.search = d.search || "duckduckgo"; },
  importSources(list: Json) { wel.imp.sources = Array.isArray(list) ? list : []; wel.imp.scanning = false; },
  importDone(r: Json) {
    const id = wel.imp.running;
    wel.imp.running = null;
    if (id && r) wel.imp.done[id] = r;
  },
};
mount(App, { target: document.body });
api("welcome_ready");
