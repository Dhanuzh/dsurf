// dsurf Tasks (Svelte). dsurf sends the tasks through window.dsurf.hub(data).
import { mount } from "svelte";
import App from "./App.svelte";
import { tk, toast, type Json } from "./state.svelte";
import { api } from "../lib/bridge";

window.dsurf = {
  update(state: unknown) { dsurfTheme.apply(state); },
  hub(data: Json) { tk.H = data; },
  toast,
};
mount(App, { target: document.body });
api("tasks_ready");
