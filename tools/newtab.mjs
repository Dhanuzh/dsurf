// How long a new tab takes until its Start page is complete on screen (sky,
// tiles and widgets included). Its own throwaway profile.
//   node newtab.mjs <dsurf.exe> [runs] [ms the page made ahead rests before each]
import { Dsurf, pages, profile, sleep, until } from "./drive.mjs";

const [exe, runs = "5", gap = "5000"] = process.argv.slice(2);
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
  await sleep(3000);
  const all = [], done = new Set();
  // The page made ahead of time notes by itself when it shows, and how
  // complete it is then. Asked before it goes to rest, then left alone.
  const arm = async () => {
    for (const end = Date.now() + 12000; Date.now() < end; await sleep(200)) for (const t of await d.targets()) {
      if (!t.url.includes("start.html") || done.has(t.id)) continue;
      const p = Page.open(t); await p.ready;
      const ok = await p.eval(`document.visibilityState === "hidden" && document.readyState === "complete" && (() => { const note = () => { const v = JSON.parse(${LOOK}); if (!v.on) return requestAnimationFrame(note);
        window.__at ??= { shown: performance.timeOrigin + performance.now() };
        if (v.tiles && v.sky && v.widgets) window.__at.complete = performance.timeOrigin + performance.now(); else requestAnimationFrame(note); };
        document.addEventListener("visibilitychange", note, { once: true }); return true; })()`);
      p.ws.close();
      if (ok) { done.add(t.id); return t.id; }
    }
    return null;
  };
  for (let n = 0; n < Number(runs); n++) {
    const ahead = await arm(), at = {};
    if (!ahead) { console.log(`new tab ${n + 1}: no page was made ahead`); continue; }
    await sleep(Number(gap));
    const t0 = Date.now();
    d.cmd("new_tab").catch(() => {});
    await sleep(1500);
    const t = (await d.targets()).find((x) => x.id === ahead);
    const p = Page.open(t); await p.ready;
    const v = JSON.parse((await p.eval("JSON.stringify(window.__at || {})")) || "{}");
    p.ws.close();
    at.shown = v.shown - t0; at.complete = v.complete - t0;
    all.push(at);
    console.log(`new tab ${n + 1}: shown ${at.shown?.toFixed(0)} ms, complete ${at.complete?.toFixed(0)} ms, parts popping in for ${(at.complete - at.shown).toFixed(0)} ms`);
  }
  console.log(`median: shown ${med(all.map((a) => a.shown)).toFixed(0)} ms, complete ${med(all.map((a) => a.complete)).toFixed(0)} ms, popping in ${med(all.map((a) => a.complete - a.shown)).toFixed(0)} ms`);
} catch (e) { console.error(e); process.exitCode = 1; } finally { d.kill(); site.close(); }
