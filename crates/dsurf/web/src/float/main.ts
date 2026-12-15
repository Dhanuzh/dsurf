// dsurf command bar (Svelte). dsurf opens it with window.dsurf.open(mode)
// and sends the window state through window.dsurf.update(state).
import { mount } from "svelte";
import App from "./App.svelte";
import { bridge } from "./state.svelte";
import { api } from "../lib/bridge";

if (new URLSearchParams(location.search).get("pop")) document.documentElement.setAttribute("data-pop", "1");
window.dsurf = bridge;
mount(App, { target: document.body });
api("float_ready");
