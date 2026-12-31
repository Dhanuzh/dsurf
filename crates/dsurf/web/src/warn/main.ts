// dsurf's page in place of a load it held back (browser/site_guard.rs):
// a dangerous site, a lookalike address, or a site without encryption.
import { mount } from "svelte";
import App from "./App.svelte";
import { held, type Held } from "./state.svelte";
import { api } from "../lib/bridge";

window.dsurf = {
  update(state: unknown) { dsurfTheme.apply(state); },
  held(h: Held) { held.h = h; document.title = h.kind === "http" ? "Not secure" : "Check this address"; },
};
mount(App, { target: document.body });
api("held_ready");
