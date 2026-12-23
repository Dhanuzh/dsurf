// dsurf Agent Center (Svelte). Running tasks, schedules and the panel's run
// come with the browser state (dsurf.update); finished runs, the action log
// and the model come from dsurf.agents.
import { mount } from "svelte";
import App from "./App.svelte";
import { ag, toast, type Json } from "./state.svelte";
import { api } from "../lib/bridge";

let sig = "";
window.dsurf = {
  update(state: Json) {
    dsurfTheme.apply(state);
    // Only agent changes redraw (state pushes are frequent).
    const s = JSON.stringify([state.tasks, state.schedules, state.agent]);
    if (s !== sig) { sig = s; ag.S = { tasks: state.tasks, schedules: state.schedules, agent: state.agent }; }
  },
  agents(data: Json) { ag.A = data; },
  noteSaved(_name: string, key?: string) { if (key === "agents") toast("Saved to Notes"); },
  noteFailed(d: Json) { if (d.note?.key === "agents") toast(`Not saved: ${d.why}`); },
  toast,
};
mount(App, { target: document.body });
api("agents_ready");
