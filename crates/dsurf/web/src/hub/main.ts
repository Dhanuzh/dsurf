// dsurf Notes, Tasks and Focus panel (Svelte). dsurf sends the data
// through window.dsurf.hub(data) and an opened note through dsurf.note(n).
import { mount } from "svelte";
import App from "./App.svelte";
import { hub, openEditor, type Json } from "./state.svelte";
import { api } from "../lib/bridge";

let toastTimer = 0;
window.dsurf = {
  update(state: unknown) { dsurfTheme.apply(state); },
  hub(data: Json) {
    hub.H = data;
    if (data.pane) { hub.pane = data.pane; hub.editing = null; }
  },
  note(n: { name: string; text: string }) { hub.pane = "notes"; openEditor(n); },
  noteSaved(name: string) { if (hub.editing) hub.editing.old = name; },
  toast(t: string) {
    hub.toast = t;
    clearTimeout(toastTimer);
    toastTimer = window.setTimeout(() => (hub.toast = ""), 2000);
  },
};
mount(App, { target: document.body });
api("hub_ready");
