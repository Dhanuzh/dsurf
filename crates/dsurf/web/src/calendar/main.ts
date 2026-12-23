// dsurf Calendar page (Svelte). dsurf sends the calendars through
// window.dsurf.calendar(data).
import { mount } from "svelte";
import App from "./App.svelte";
import { cal, type Json } from "./state.svelte";
import { api } from "../lib/bridge";

let toastTimer = 0;
window.dsurf = {
  update(state: Json) { dsurfTheme.apply(state); cal.notice = state?.prefs?.meeting_notice ?? 5; },
  calendar(data: Json) { cal.list = data.calendars || []; },
  toast(msg: string) {
    cal.toast = msg;
    clearTimeout(toastTimer);
    toastTimer = window.setTimeout(() => (cal.toast = ""), 2600);
  },
};
mount(App, { target: document.body });
api("calendar_get");
