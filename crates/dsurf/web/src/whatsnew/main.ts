// dsurf What's new (Svelte): the release notes shipped inside dsurf
// (CHANGELOG.md, served as changelog.md), newest version first.
import { mount } from "svelte";
import App from "./App.svelte";
import { api } from "../lib/bridge";

window.dsurf = {
  update(state: unknown) { dsurfTheme.apply(state); },
};
mount(App, { target: document.body });
api("whatsnew_ready");
