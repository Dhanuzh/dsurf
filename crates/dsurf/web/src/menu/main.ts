// dsurf's glass page menu (Svelte). dsurf opens it with
// window.dsurf.menu(id, items).
import { mount } from "svelte";
import App from "./App.svelte";
import { menu, type Item } from "./state.svelte";
import { api } from "../lib/bridge";

window.dsurf = {
  update(state: unknown) { dsurfTheme.apply(state); },
  menu(id: number, list: Item[]) {
    if (!menu.done) menu.finish();
    menu.id = id;
    menu.root = Array.isArray(list) ? list : [];
    menu.stack = [];
    menu.sel = -1;
    menu.done = false;
    menu.opened = Date.now();
    menu.fit();
    const m = document.getElementById("m");
    if (m) {
      m.classList.remove("in");
      void m.offsetWidth;
      m.classList.add("in");
    }
  },
};
mount(App, { target: document.body });
api("menu_ready");
