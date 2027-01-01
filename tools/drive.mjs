// Drives a throwaway copy of dsurf over WebView2's DevTools port (Windows,
// Node 22+). Its own profile and notes folder; only the process started here
// is ever stopped. Used by crash-test.mjs and update-test.mjs.
import { spawn, execFileSync } from "node:child_process";
import { createServer } from "node:http";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

export async function until(what, secs, f) {
  const end = Date.now() + secs * 1000;
  for (;;) {
    let v;
    try { v = await f(); } catch { v = null; }
    if (v) return v;
    if (Date.now() > end) throw new Error(`timed out: ${what}`);
    await sleep(150);
  }
}

/** Plain pages on 127.0.0.1, so nothing leaves the computer. */
export async function pages() {
  const s = createServer((q, r) => {
    r.setHeader("content-type", "text/html");
    r.end(`<title>Page ${q.url}</title><h1>${q.url}</h1><p>Test page</p>`);
  });
  await new Promise((r) => s.listen(0, "127.0.0.1", r));
  return { url: `http://127.0.0.1:${s.address().port}`, close: () => { s.closeAllConnections(); s.close(); } };
}

/** A new profile folder: no welcome page, no updates, no "what's new". */
export function profile(prefs = {}) {
  const root = mkdtempSync(join(tmpdir(), "dsurf-drive-"));
  const dir = join(root, "profile");
  for (const d of ["profile", "notes", "downloads"]) mkdirSync(join(root, d));
  writeFileSync(join(dir, "welcome-done"), "1");
  writeFileSync(join(dir, "prefs.json"), JSON.stringify({ auto_update: false, seen_version: "", download_dir: join(root, "downloads"), ...prefs }));
  return { root, dir, notes: join(root, "notes") };
}

export class Dsurf {
  static async start(exe, prof, url, args = "", own = []) {
    const d = new Dsurf();
    d.prof = prof;
    const port = join(prof.dir, "UI", "EBWebView", "DevToolsActivePort");
    d.proc = spawn(exe, [`--user-data-dir=${prof.dir}`, "--no-single-instance", ...(url ? [`--url=${url}`] : []), ...own], {
      stdio: "ignore",
      env: { ...process.env, DSURF_NOTES_DIR: prof.notes, DSURF_LOG_FILE: join(prof.root, "dsurf.log"), ...(process.env.DRIVE_TRACE ? { DSURF_TRACE: "1" } : {}), WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=0 ${args}` },
    });
    d.proc.on("exit", () => (d.exited = true));
    try {
      // The file of the last run may still be there: only a port that answers
      // with dsurf's sidebar counts.
      d.port = await until("dsurf's DevTools port", 40, async () => {
        const n = readFileSync(port, "utf8").split("\n")[0].trim();
        return (await d.targets(n)).some((x) => x.url.includes("index.html")) && n;
      });
      await until("the sidebar", 40, () => d.side("!!document.querySelector('.tab') && !!window.dsurf"));
    } catch (e) { d.kill(); throw e; }
    return d;
  }
  async targets(port = this.port) { return (await fetch(`http://127.0.0.1:${port}/json`)).json(); }
  /** DevTools calls, one after another on one connection, on the first page
   * whose address has `part`; answers the last one's result. */
  async calls(part, list, port = this.port) {
    const t = (await this.targets(port)).find((x) => x.url.includes(part) && x.webSocketDebuggerUrl);
    if (!t) throw new Error(`no page ${part}`);
    const ws = new WebSocket(t.webSocketDebuggerUrl);
    try {
      await new Promise((ok, no) => { ws.onopen = ok; ws.onerror = () => no(new Error("DevTools socket")); });
      let last, id = 0;
      for (const [method, params] of list) {
        if (method === "wait") { await sleep(params); continue; }
        id++;
        last = await new Promise((ok, no) => {
          const late = setTimeout(() => no(new Error(`no answer: ${method}`)), 15000);
          ws.onmessage = (m) => { const v = JSON.parse(m.data); if (v.id === id) { clearTimeout(late); v.error ? no(new Error(v.error.message)) : ok(v.result); } };
          ws.onclose = () => { clearTimeout(late); no(new Error("page closed")); };
          ws.send(JSON.stringify({ id, method, params }));
        });
      }
      return last;
    } finally { ws.onclose = null; ws.close(); }
  }
  call(part, method, params, port) { return this.calls(part, [[method, params]], port); }
  async eval(part, expression) {
    const r = await this.call(part, "Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text);
    return r.result.value;
  }
  side(js) { return this.eval("index.html", js); }
  /** A command, sent as the sidebar's buttons do. */
  cmd(cmd, args = {}) {
    const c = encodeURIComponent(JSON.stringify({ cmd, ...args }));
    return this.side(`fetch("/api?w=" + new URLSearchParams(location.search).get("w") + "&c=${c}").then(async (r) => (await r.text(), r.ok))`);
  }
  tabs() { return this.side("[...document.querySelectorAll('.tab')].map((t) => t.innerText.trim())"); }
  /** As pulling the plug on the program: no goodbye, no last save. */
  kill() { if (!this.exited) try { execFileSync("taskkill", ["/PID", String(this.proc.pid), "/T", "/F"], { stdio: "ignore" }); } catch {} }
  /** As closing the window. */
  async quit() {
    try { execFileSync("taskkill", ["/PID", String(this.proc.pid)], { stdio: "ignore" }); } catch {}
    try { await until("dsurf to quit", 15, () => this.exited); } finally { this.kill(); }
    await sleep(800);
  }
}

export function readJson(...at) { return JSON.parse(readFileSync(join(...at), "utf8")); }
export function check(ok, what) {
  console.log(`${ok ? "ok  " : "FAIL"} ${what}`);
  if (!ok) process.exitCode = 1;
}
