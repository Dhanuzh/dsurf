// dsurf bookmarks bar (Svelte). dsurf sends the bookmarks through
// window.dsurf.bar(list) ("little" in a little window) and the window
// state through dsurf.update(state).
import { mount, tick } from "svelte";
import App from "./App.svelte";
import { bar, type Json } from "./state.svelte";
import { api } from "../lib/bridge";

// The grip at the top centre shimmers while the page loads; a redirect
// hop (off and on within a moment) does not restart it.
let gripOff = 0;
function gripLoading(on: boolean) {
  if (on) { clearTimeout(gripOff); gripOff = 0; bar.loading = true; return; }
  if (!bar.loading || gripOff) return;
  gripOff = window.setTimeout(() => { gripOff = 0; bar.loading = false; }, 180);
}

let lastFrame: string | null = null;
window.dsurf = {
  update(state: Json) {
    dsurfTheme.apply(state);
    gripLoading(!!(state.nav && state.nav.loading));
    bar.little = !!state.little;
    bar.S = state;
    const solid = (dsurfTheme as unknown as { solidBg: string | null }).solidBg;
    if (solid && solid !== lastFrame) {
      lastFrame = solid;
      document.documentElement.style.setProperty("--frame", lastFrame);
    }
  },
  pulled(on: boolean) { bar.pulled = on; },
  bar(list: Json[] | "little") {
    if (list === "little") bar.little = true;
    else { bar.little = false; bar.list = list; }
    bar.drawn++;
    // Told once the bar is drawn.
    tick().then(() => api("bookmarks_bar_rendered", { n: list === "little" ? 1 : Math.max(1, list.length) }));
  },
};
mount(App, { target: document.body });
api("bookmarks_bar_ready");
