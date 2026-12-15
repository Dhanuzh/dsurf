// dsurf split picker (Svelte). dsurf sends the window state through
// window.dsurf.update(state).
import { mount } from "svelte";
import App from "./App.svelte";
import { pick } from "./state.svelte";

window.dsurf = {
  update(state: unknown) { pick.S = state; dsurfTheme.apply(state); },
};
mount(App, { target: document.body });
