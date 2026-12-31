// How long a new tab takes until its Start page is complete on screen (sky,
// tiles and widgets included). Its own throwaway profile.
//   node newtab.mjs <dsurf.exe> [runs] [ms between new tabs]
import { Dsurf, pages, profile, sleep, until } from "./drive.mjs";

const [exe, runs = "6", gap = "4500"] = process.argv.slice(2);
if (!exe) { console.log("node newtab.mjs <dsurf.exe> [runs] [ms between]"); process.exit(2); }

/** One DevTools connection per page, kept open: asking is then ~1 ms. */
class Page {
  static open(t) {
    const p = new Page();
    p.id = 0; p.wait = new Map(); p.ws = new WebSocket(t.webSocketDebuggerUrl);
    p.ws.onmessage = (m) => { const v = JSON.parse(m.data); p.wait.get(v.id)?.(v.result?.result?.value); p.wait.delete(v.id); };
    p.ready = new Promise((ok) => { p.ws.onopen = ok; p.ws.onerror = ok; });
    return p;
  }
  eval(expression) {
    return new Promise((ok) => {
      const id = ++this.id;
      this.wait.set(id, ok);
      setTimeout(() => { this.wait.delete(id); ok(null); }, 1000);
      try { this.ws.send(JSON.stringify({ id, method: "Runtime.evaluate", params: { expression, returnByValue: true } })); } catch { ok(null); }
    });
  }
}
const LOOK = `JSON.stringify({ on: document.visibilityState === "visible" && innerWidth > 50,
  tiles: document.querySelectorAll("#tiles .tile").length > 0, sky: (document.querySelector("#sky")?.width || 0) > 300,
  widgets: document.querySelectorAll("#widgets > *").length > 0, focus: document.activeElement?.id === "q" && document.hasFocus() })`;

const site = await pages();
const d = await Dsurf.start(exe, profile(), site.url + "/one");
const med = (a) => [...a].sort((x, y) => x - y)[Math.floor(a.length / 2)];
try {
  await sleep(6000);
  const all = [];
  for (let n = 0; n < Number(runs); n++) {
    const open = new Map(), at = {};
    let ahead = null;
    const known = new Set();
    for (const t of await d.targets()) if (t.url.includes("start.html")) {
      known.add(t.id);
      const p = Page.open(t); await p.ready;
      // A page made ahead of time notes by itself when it shows, and how
      // complete it is then (asking many hidden pages would slow it down).
      if ((await p.eval("document.visibilityState")) === "hidden" && !(await p.eval("!!window.__seen"))) {
        await p.eval(`(() => { const note = () => { const v = JSON.parse(${LOOK}); if (!v.on) return requestAnimationFrame(note);
          window.__at ??= { shown: performance.timeOrigin + performance.now() };
          if (v.tiles && v.sky && v.widgets) window.__at.complete = performance.timeOrigin + performance.now(); else requestAnimationFrame(note); };
          document.addEventListener("visibilitychange", () => { window.__seen = true; note(); }, { once: true }); })()`);
        ahead = p;
      } else { await p.eval("window.__seen = true"); p.ws.close(); }
    }
    const t0 = Date.now();
    d.cmd("new_tab").catch(() => {});
    if (ahead) {
      await sleep(1200);
      const v = JSON.parse((await ahead.eval("JSON.stringify(window.__at || {})")) || "{}");
      if (v.shown) { at.shown = v.shown - t0; at.complete = v.complete - t0; }
      ahead.ws.close();
    } else while (Date.now() - t0 < 4000 && !at.complete) {
      for (const t of await d.targets()) if (t.url.includes("start.html") && !known.has(t.id) && !open.has(t.id)) { const p = Page.open(t); await p.ready; open.set(t.id, p); }
      for (const p of open.values()) {
        const v = JSON.parse((await p.eval(LOOK)) || "{}"), ms = Date.now() - t0;
        if (v.on) at.shown ??= ms;
        if (v.on && v.tiles && v.sky && v.widgets) at.complete ??= ms;
      }
      await sleep(2);
    }
    for (const p of open.values()) p.ws.close();
    all.push(at);
    console.log(`new tab ${n + 1}: shown ${at.shown?.toFixed(0)} ms, complete ${at.complete?.toFixed(0)} ms, parts popping in for ${(at.complete - at.shown).toFixed(0)} ms`);
    await sleep(Number(gap));
  }
  console.log(`median: shown ${med(all.map((a) => a.shown)).toFixed(0)} ms, complete ${med(all.map((a) => a.complete)).toFixed(0)} ms, popping in ${med(all.map((a) => a.complete - a.shown)).toFixed(0)} ms`);
} catch (e) { console.error(e); process.exitCode = 1; } finally { d.kill(); site.close(); }
