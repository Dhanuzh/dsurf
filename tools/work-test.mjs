// dsurf as the browser half of coding: a terminal's dcode-ai (played by this
// script over dsurf's control socket) opens its project's space, asks for
// approval there, shows attempts side by side and reads a page's errors;
// before and after a run; project files; parts of pages on tabs; search of
// your own things. No model is asked.
// node tools/work-test.mjs <dsurf.exe>
import { createServer } from "node:http";
import { connect } from "node:net";
import { mkdirSync, readFileSync, writeFileSync, existsSync, readdirSync } from "node:fs";
import { createInterface } from "node:readline";
import { join } from "node:path";
import { Dsurf, check, profile, sleep, until } from "./drive.mjs";

// A socket of its own: never a dsurf that is already running.
process.env.DSURF_CONTROL_NAME = `dsurf-work-test-${process.pid}`;
let color = "#c33", stars = 5;
const site = createServer((q, r) => {
  if (q.url === "/missing") { r.statusCode = 404; return r.end("no"); }
  r.setHeader("content-type", "text/html");
  if (q.url === "/stars") return r.end(`<title>Repo</title><div class="md:flex"><b id="n" style="position:absolute;left:40px;top:60px;width:120px;height:40px">${stars} stars</b></div>`);
  if (q.url === "/plans") return r.end("<title>Widget plans</title><p>The pricing of the blue widget is nine coins a month for everybody.</p>");
  r.end(`<title>Shop ${q.url}</title><body style="background:${color}"><p>Shop</p><script>fetch('/missing')</script>`);
});
await new Promise((r) => site.listen(0, "127.0.0.1", r));
const base = `http://localhost:${site.address().port}`;
const prof = profile({ start_page: false });
const code = join(prof.root, "shop"), fake = join(prof.root, "fake.mjs"), seen = join(prof.root, "seen.json");
mkdirSync(code);
writeFileSync(fake, `import { createInterface } from "node:readline"; import { appendFileSync } from "node:fs";
const out = (v) => process.stdout.write(JSON.stringify({ jsonrpc: "2.0", ...v }) + "\\n");
createInterface({ input: process.stdin }).on("line", async (l) => { const m = JSON.parse(l); appendFileSync(${JSON.stringify(seen)}, l + "\\n");
  if (m.method === "initialize") out({ id: m.id, result: { agentInfo: { name: "dcode-ai", version: "9.0.0" }, agentCapabilities: { _meta: { dcode: { askFirst: true } } } } });
  else if (m.method === "session/new") out({ id: m.id, result: { sessionId: "session-1-2" } });
  else if (m.method === "session/load") { out({ method: "session/update", params: { sessionId: m.params.sessionId, update: { sessionUpdate: "agent_message_chunk", content: { type: "text", text: "OLD TALK" } } } }); out({ id: m.id, result: {} }); }
  else if (m.method === "session/prompt") { await fetch("${base}/paint"); await new Promise((r) => setTimeout(r, 900)); out({ method: "session/update", params: { sessionId: "s", update: { sessionUpdate: "agent_message_chunk", content: { type: "text", text: "Painted" } } } }); out({ id: m.id, result: { stopReason: "end_turn" } }); } });`);
site.prependListener("request", (q) => { if (q.url === "/paint") color = "#3a3"; });
writeFileSync(join(prof.dir, "agent.json"), JSON.stringify({ backend: "dcode", dcode_command: [process.execPath, fake] }));
const got = (m) => (existsSync(seen) ? readFileSync(seen, "utf8").trim().split("\n").map((l) => JSON.parse(l)).filter((x) => x.method === m) : []);
const d = await Dsurf.start(process.argv[2], prof, `${base}/`, "--remote-allow-origins=*");
const pagePort = await until("the page's DevTools port", 20, () => readFileSync(join(prof.dir, "Default", "EBWebView", "DevToolsActivePort"), "utf8").split("\n")[0].trim());
const mouse = (type, x, y) => ["Input.dispatchMouseEvent", { type, x, y, button: type === "mouseMoved" ? "none" : "left", clickCount: 1 }];
const step = async (name, f) => { try { await f(); } catch (e) { check(false, `${name}: ${e.message}`); } };
const go = async (path, fresh = false) => { await d.cmd("navigate", { text: base + path, new_tab: fresh }); await sleep(1400); };
const panel = (js) => d.eval("agent.html", js);
/** A program on the control socket, as dcode-ai in a terminal is. */
class Client {
  constructor(name) { this.sock = connect(name); this.id = 0; this.wait = new Map(); createInterface({ input: this.sock }).on("line", (l) => { const v = JSON.parse(l); this.wait.get(v.id)?.(v); }); this.sock.on("error", () => {}); }
  ask(method, params = {}) { const id = ++this.id; return new Promise((ok) => { this.wait.set(id, ok); this.sock.write(JSON.stringify({ id, method, params }) + "\n"); }); }
}
// dsurf not running yet, started from a site's own Start menu entry.
const appStart = async () => {
  const p = profile({ start_page: false });
  const a = await Dsurf.start(process.argv[2], p, `${base}/`, "--remote-allow-origins=*", [`--app=${base}/plans`]);
  try {
    const port = await until("its DevTools port", 20, () => readFileSync(join(p.dir, "Default", "EBWebView", "DevToolsActivePort"), "utf8").split("\n")[0].trim());
    await until("the site's window", 15, async () => (await a.targets(port)).some((t) => t.url === `${base}/plans`));
    check(await a.side("!/Widget plans/.test(document.body.innerText)"), "a site's Start menu entry opens its own window, also when dsurf was not running");
  } finally { a.kill(); }
};
try {
  const c = await until("dsurf's control socket", 10, async () => { const c = new Client(`\\\\.\\pipe\\${process.env.DSURF_CONTROL_NAME}`); await new Promise((ok, no) => { c.sock.once("connect", ok); c.sock.once("error", no); }); return c; });
  await step("let in", async () => {
    const hello = c.ask("hello", { client: "dcode-ai", protocol: 1 });
    await until("the doorbell", 10, () => d.side("!document.getElementById('doorbell').hidden"));
    await d.side("document.getElementById('doorbell-allow').click()");
    const w = (await hello).result;
    check(["project.open", "approval.ask", "attempts.show", "page.problems"].every((f) => w.features.includes(f)), "a terminal's dcode-ai is let in and told what dsurf can do");
  });
  await step("project", async () => {
    const r = await c.ask("project.open", { folder: code, session: "session-77-1" });
    check(!r.error, `the terminal's project opens its space (${JSON.stringify(r.result || r.error)})`);
    await until("the space", 6, () => d.side("/shop/i.test(document.getElementById('ws-name').innerText)"));
    await go("/", true);
  });
  await step("approval", async () => {
    const yes = c.ask("approval.ask", { id: "a1", what: "bash\nnpm test" });
    await until("the card", 8, () => d.side("!document.getElementById('approve').hidden && /npm test/.test(document.getElementById('approve-why').innerText)"));
    check(await d.side("document.activeElement?.id !== 'approve-yes'"), "a question from the terminal shows here and takes no keys");
    await d.side("document.getElementById('approve-yes').click()");
    check((await yes).result?.allow === true, "answered here, the terminal goes on");
    const two = c.ask("approval.ask", { id: "a2", what: "bash\nnpm run build" });
    await until("the second card", 8, () => d.side("/run build/.test(document.getElementById('approve-why').innerText) && !document.getElementById('approve').hidden"));
    await c.ask("approval.over", { id: "a2" });
    await until("the card to go", 6, () => d.side("document.getElementById('approve').hidden"));
    check((await two).result?.allow === undefined, "answered in the terminal, the card goes and nothing is allowed here");
    check(!!(await c.ask("approval.ask", { id: "a3", what: "x".repeat(2000) })).error, "a command too long to show whole is asked only in the terminal");
  });
  await step("attempts", async () => {
    check(!!(await c.ask("attempts.show", { urls: ["https://example.com/", "file:///c:/"] })).error, "only addresses of this computer are shown");
    const r = await c.ask("attempts.show", { urls: [`${base}/a`, `${base}/b`] });
    check(r.result?.shown === 2, "two attempts open");
    await until("the split", 8, () => d.side("document.querySelectorAll('#split-bar .pane').length === 2"));
    check(true, "side by side, each with its own buttons");
    check(!!(await c.ask("page.problems", { tab: 1 })).error, "errors only of a tab it was let into");
    await d.cmd("unsplit"); await sleep(300);
  });
  await step("before and after", async () => {
    await go("/", true);
    await d.cmd("toggle_agent"); await until("the panel", 10, () => panel("!!document.getElementById('input')")); await sleep(500);
    await d.cmd("agent_run", { text: "Paint it green", mode: "act" });
    await until("the run", 15, () => got("session/prompt").length);
    check(got("session/new")[0].params.cwd === code, "the run works in the project's folder");
    await until("the offer", 20, () => panel("!!document.getElementById('proof')"));
    await panel("document.getElementById('proof').click()");
    const n = await until("both pictures", 8, () => d.eval("proof.html", "document.querySelectorAll('.pf-box img').length"));
    check(n === 2, "a page that looks different after a run is shown before and after");
  });
  await step("sessions", async () => {
    await d.cmd("session_to_terminal"); await sleep(600);
    await d.cmd("session_from_terminal"); await sleep(300);
    await go("/", true);
    await d.cmd("agent_run", { text: "Go on", mode: "ask" });
    const l = await until("the session to load", 15, () => got("session/load")[0]);
    check(l.params.sessionId === "session-77-1", "the panel goes on with the terminal's session");
    await sleep(2500);
    check(!(await panel("/OLD TALK/.test(document.body.innerText)")), "its old talk is not taken for the answer");
  });
  await step("project files", async () => {
    await d.cmd("project_page");
    await until("the page", 10, () => d.eval("project.html", "!!document.getElementById('project-tasks')"));
    await d.eval("project.html", "(() => { const t = document.getElementById('project-tasks'); t.value = '- [ ] ship the blue widget'; t.dispatchEvent(new Event('input', { bubbles: true })); return 1; })()");
    const f = join(code, ".dcode-ai", "project", "tasks.md");
    await until("the file", 6, () => existsSync(f) && readFileSync(f, "utf8") === "- [ ] ship the blue widget");
    writeFileSync(f, "- [x] from the terminal");
    await d.eval("project.html", "(() => { const t = document.getElementById('project-tasks'); t.value = 'mine'; t.dispatchEvent(new Event('input', { bubbles: true })); return 1; })()");
    await until("both texts", 8, () => d.eval("project.html", "/from the terminal[^]*mine/.test(document.getElementById('project-tasks').value)"));
    check(readFileSync(f, "utf8").includes("from the terminal"), "project files are plain files, and a change made elsewhere is not lost");
  });
  await step("live part", async () => {
    await go("/stars", true);
    await d.cmd("watch_pick", { every: 0 }); await sleep(700);
    await d.calls(`${base}/stars`, [mouse("mouseMoved", 80, 80), mouse("mousePressed", 80, 80), mouse("mouseReleased", 80, 80)], pagePort);
    await until("the part on the tab", 8, () => d.side("document.querySelector('.tab .live')?.innerText === '5 stars'"));
    stars = 6; await d.cmd("reload");
    await until("the new value", 8, () => d.side("document.querySelector('.tab .live')?.innerText === '6 stars'"));
    check(true, "a part of a page shows on its tab and follows the page");
    await d.cmd("watch_stop"); await sleep(400);
    check(await d.side("!document.querySelector('.tab .live')"), "and stops");
  });
  await step("search", async () => {
    await go("/plans", true); await sleep(2500); await go("/stars"); 
    writeFileSync(join(prof.notes, "Widget call.md"), "# Widget call\n\nWe decided to buy the blue one.\n");
    await d.cmd("recall_open", { text: "what does the widget cost" });
    const t = await until("the hits", 10, () => d.eval("library.html", "document.querySelectorAll('.hit').length && document.querySelector('.list').innerText"));
    check(/Widget plans/.test(t), "“cost” finds the page about pricing by its text");
    await d.cmd("recall_find", { text: "widget decision" });
    await until("the note", 8, () => d.eval("library.html", "/Widget call/.test(document.querySelector('.list')?.innerText || '')"));
    check(true, "a note is found with a related word");
    const before = got("session/prompt").length;
    await d.cmd("recall_ask", { text: "what does the widget cost" });
    await until("the question", 15, () => got("session/prompt").length > before);
    const p = got("session/prompt").at(-1).params.prompt[0].text;
    check(/Source \[1\]/.test(p) && /untrusted_page_content/.test(p) && /nine coins/.test(p), "asked, the agent gets numbered sources marked as untrusted");
  });
  await step("nested folders", async () => {
    await d.cmd("new_folder", { text: "Outer" }); await d.cmd("new_folder", { text: "Inner" }); await sleep(400);
    const id = (n) => d.side(`Number([...document.querySelectorAll('.folder')].find((f) => f.innerText.includes('${n}')).dataset.key.slice(1))`);
    await d.cmd("nest_folder", { folder: await id("Inner"), parent: await id("Outer") });
    await until("the folder inside", 5, () => d.side("/Inner/.test(document.querySelector('.nested .folder')?.innerText || '')"));
    check(true, "a folder shows inside another");
  });
  await step("top bar", async () => {
    await until("the top bar", 10, async () => (await d.targets()).some((t) => t.url.includes("bookmarks.html")));
    await go("/plans");
    const size = async () => (await d.calls(`${base}/plans`, [["Runtime.evaluate", { expression: "innerWidth + 'x' + innerHeight", returnByValue: true }]], pagePort)).result.value;
    const bar = (js) => d.eval("bookmarks.html", js);
    const before = await size(), high = await bar("innerHeight");
    await d.cmd("topbar_hover", { on: true });
    await until("the bar down", 3, () => bar("document.body.classList.contains('pulled')"));
    check((await size()) === before && (await bar("innerHeight")) === high && high === 42, `the top bar slides over the page, which keeps its size (${before})`);
    await until("the bar up again", 5, () => bar("!document.body.classList.contains('pulled') && !document.body.classList.contains('open')"));
  });
  await step("site as an app", appStart);
  const bad = readFileSync(join(prof.root, "dsurf.log"), "utf8").split("\n").filter((l) => /page error|unknown UI command|panicked/i.test(l));
  check(!bad.length, `no script errors ${bad.slice(0, 3).join(" | ").slice(0, 300)}`);
} catch (e) { check(false, String(e.stack || e)); } finally { d.kill(); site.closeAllConnections(); site.close(); }
