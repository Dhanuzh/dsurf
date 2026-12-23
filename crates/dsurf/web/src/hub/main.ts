// dsurf Notes, Tasks and Focus panel (Svelte). dsurf sends the data
// through window.dsurf.hub(data) and an opened note through dsurf.note(n).
import { mount } from "svelte";
import App from "./App.svelte";
import { flushSave, hub, openEditor, saveFailed, type Json } from "./state.svelte";
import { api } from "../lib/bridge";

let toastTimer = 0;
window.dsurf = {
  update(state: unknown) { dsurfTheme.apply(state); },
  hub(data: Json) {
    hub.H = data;
    if (!data.pane && !data.note) return;
    if (data.pane) {
      flushSave();
      if (!hub.unsaved) { hub.pane = data.pane; hub.editing = null; }
    }
    if (data.note) openEditor(data.note);
    api("hub_seen");
  },
  note(n: { name: string; text: string }) { hub.pane = "notes"; openEditor(n); },
  noteSaved(name: string, key?: string) {
    if (hub.editing?.key !== key || !hub.editing) return; // another note's save
    hub.editing.old = name;
    hub.unsaved = "";
  },
  noteFailed(d: Json) { if (/^h/.test(d.note?.key || "")) saveFailed(d.why, d.note); },
  toast(t: string) {
    hub.toast = t;
    clearTimeout(toastTimer);
    toastTimer = window.setTimeout(() => (hub.toast = ""), 2000);
  },
};
mount(App, { target: document.body });
api("hub_ready");
