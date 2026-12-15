// dsurf Work (Svelte). dsurf sends the works through window.dsurf.works(data).
import { mount } from "svelte";
import App from "./App.svelte";
import { toast, wk, type Json } from "./state.svelte";
import { api } from "../lib/bridge";

window.dsurf = {
  update(state: unknown) { dsurfTheme.apply(state); },
  works(data: Json) {
    wk.D = data;
    // A dragged card's place now comes from dsurf.
    if (data.work) {
      for (const n of data.work.nodes) {
        const m = wk.moved[n.id];
        if (m && n.pos && Math.abs(n.pos[0] - m[0]) < 1 && Math.abs(n.pos[1] - m[1]) < 1) delete wk.moved[n.id];
      }
    }
  },
  toast,
};
mount(App, { target: document.body });
api("work_ready");
