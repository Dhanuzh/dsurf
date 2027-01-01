// dsurf Boost editor (Svelte). dsurf sends the site and its boost through
// window.dsurf.boost(data).
import { mount } from "svelte";
import App from "./App.svelte";
import { DEFAULT, boost } from "./state.svelte";
import { api } from "../lib/bridge";

let toastTimer = 0;
let lastActive: unknown = null;
window.dsurf = {
  update(state: { active?: unknown }) {
    dsurfTheme.apply(state);
    // Switched tab: load that site's boost.
    if (lastActive !== null && state.active !== lastActive) api("boost_ready");
    lastActive = state.active;
  },
  boost(data: { host: string | null; boost?: Partial<typeof DEFAULT>; js?: string | null; fonts: string[] }) {
    if (!boost.fonts.length) boost.fonts = data.fonts || [];
    if (boost.host !== data.host) boost.js = data.js || "";
    boost.host = data.host;
    boost.B = { ...DEFAULT, ...(data.boost || {}) };
    // A font the boost uses that is not in the list joins it.
    if (boost.B.font && !boost.fonts.includes(boost.B.font)) boost.fonts = [...boost.fonts, boost.B.font];
  },
  toast(t: string) {
    boost.toast = t;
    clearTimeout(toastTimer);
    toastTimer = window.setTimeout(() => (boost.toast = ""), 2200);
  },
};
mount(App, { target: document.body });
api("boost_ready");
