// dsurf Settings (Svelte). dsurf sends data through window.dsurf.settings(data)
// and live browser state through window.dsurf.update(state); changes go back
// through /api, as in the other pages.
import { mount } from "svelte";
import App from "./App.svelte";
import "./search.css";
import { app, toast } from "./state.svelte";
import { api } from "../lib/bridge";

// eslint-disable-next-line @typescript-eslint/no-explicit-any
type Json = any;

// Settings that arrive while the user types in a field wait until they leave it.
let waiting: Json = null;
function typing(): boolean {
  const a = document.activeElement;
  return !!(a && a.matches("input.input, textarea") && document.getElementById("content")?.contains(a));
}
document.addEventListener("focusout", () => {
  setTimeout(() => {
    if (waiting && !typing()) { app.D = waiting; waiting = null; }
  }, 0);
});

window.dsurf = {
  update(state: Json) {
    app.S = state;
    dsurfTheme.apply(state);
  },
  settings(data: Json) {
    if (data.pane) { app.pane = data.pane; app.query = ""; }
    if (app.D && typing()) { waiting = data; return; }
    waiting = null;
    app.justSet = {};
    app.D = data;
  },
  toast,
  sitePermissions(list: Json) { app.sitePerms = Array.isArray(list) ? list : []; },
  agentResult(r: Json) {
    if (r.kind === "models") {
      if (r.ok) {
        app.agentModels = r.models || [];
        app.agentNote = { text: `${app.agentModels.length} models: pick one in the Model box`, cls: "muted" };
      } else app.agentNote = { text: r.text, cls: "muted err" };
    } else app.agentNote = { text: r.text, cls: r.ok ? "muted ok" : "muted err" };
  },
  tabList(list: Json) { app.tabs = Array.isArray(list) ? list : []; },
  sounds(list: Json) { app.sounds = Array.isArray(list) ? list : []; },
  passwords(list: Json) { app.passwords = Array.isArray(list) ? list : []; },
  agentLog(list: Json) { app.agentLog = Array.isArray(list) ? list : []; },
  updateResult(r: Json) { app.update = r; },
  importSources(list: Json) {
    const I = app.imp;
    I.sources = Array.isArray(list) ? list : [];
    I.scanning = false;
    if (!I.sel && I.sources[0]) { I.sel = I.sources[0].id; I.profile = I.sources[0].profiles[0] ? I.sources[0].profiles[0].id : ""; }
  },
  importDone(r: Json) { app.imp.running = false; app.imp.result = r; },
};

mount(App, { target: document.body });
api("settings_ready");
