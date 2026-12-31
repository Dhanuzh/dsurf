// The page guard, in a throwaway dsurf: dangerous sites, lookalike
// addresses, https first, and "Forget this site". All names lead to a small
// server on this computer. node tools/safety-test.mjs <dsurf.exe>
import { createServer } from "node:http";
import { mkdirSync, writeFileSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { Dsurf, check, profile, readJson, sleep, until } from "./drive.mjs";

const seen = [];
let again = null;
const server = createServer((q, r) => {
  seen.push(`${q.headers.host}${q.url}`);
  if (q.url === "/set") again = q.headers.cookie || "";
  if (q.url === "/file") { r.setHeader("content-disposition", "attachment; filename=a.txt"); return r.end("x"); }
  r.setHeader("content-type", "text/html");
  if (q.url === "/set") r.setHeader("set-cookie", "a=1; Max-Age=9999; Path=/");
  r.end(`<title>${q.headers.host}</title><h1>${q.headers.host}${q.url}</h1>`);
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const port = server.address().port;

const prof = profile();
mkdirSync(join(prof.dir, "Shields", "guard"), { recursive: true });
// Fresh files: nothing is downloaded.
writeFileSync(join(prof.dir, "Shields", "guard", "phishing-hosts.txt"), "# test\nevil.example\n");
writeFileSync(join(prof.dir, "Shields", "guard", "malware-hosts.txt"), "# test\n");

const local = `http://127.0.0.1:${port}/start`;
const d = await Dsurf.start(process.argv[2], prof, local, `--host-resolver-rules="MAP *.example 127.0.0.1:${port}, MAP *.com 127.0.0.1:${port}"`);
try {
  // The page is there a moment before its buttons are.
  const ready = (t) => until(`"${t}" on the warning`, 15, async () => { const w = await warn(); return w.includes(t) && w.includes("Go back") && w; });
  const warn = () => d.eval("warn.html", "document.querySelector('main')?.innerText || ''").catch(() => "");
  const press = (t) => d.eval("warn.html", `[...document.querySelectorAll("button")].find((b) => b.innerText.trim().startsWith(${JSON.stringify(t)})).click()`);
  const gone = () => until("the warning to close", 8, async () => !(await d.targets()).some((t) => t.url.includes("warn.html")));
  const open = (url, new_tab = false) => d.cmd("navigate", { text: url, new_tab });
  const has = (p) => seen.some((s) => s === p);

  await open("https://evil.example/login");
  check((await ready("reported as dangerous")).includes("reported as dangerous"), "a listed site is held back");
  check(!seen.some((s) => s.includes("evil")), "nothing was asked from it");
  await press("Go back"); await gone();
  await until("one tab", 5, async () => (await d.tabs()).length === 1);
  check(true, "Go back leaves the page that was open");

  await open("http://paypa1.com/");
  check((await ready("really paypal.com")).includes("really paypal.com"), "a lookalike address is held back");
  await press("Go back"); await gone();

  await open("http://plain.example/a");
  const text = await ready("no secure connection");
  check(text.includes("no secure connection"), "a site without https asks first");
  check(!has("plain.example/a"), "nothing was sent unencrypted before the answer");
  await press("Open anyway"); await gone();
  await until("the plain page", 10, () => has("plain.example/a"));
  check(true, "Open anyway loads it");
  await open("http://plain.example/b");
  await until("the second plain page", 10, () => has("plain.example/b"));
  check(!(await warn()), "it is remembered for the site");

  await open("http://new.example/", true);
  await ready("no secure connection");
  const before = (await d.tabs()).length;
  await press("Go back"); await gone();
  check((await d.tabs()).length === before - 2 || (await d.tabs()).length === 1, "Go back closes a tab that never had a page");

  await open("http://plain.example/set");
  await until("the cookie page", 10, () => has("plain.example/set"));
  await sleep(800);
  await d.cmd("forget_site");
  await sleep(300);
  check((await d.side("document.body.innerText")).includes("Forget plain.example?"), "Forget this site asks first");
  await d.cmd("forget_site_sure", { site: "plain.example" });
  await sleep(2500);
  check(!JSON.stringify(readJson(prof.dir, "Default", "dsurf-history.json")).includes("plain.example/b"), "its history is gone");
  check(!(readJson(prof.dir, "prefs.json").http_sites || []).includes("plain.example"), "it asks again about encryption");
  check(/forgot a site \([1-9]/.test(readFileSync(join(prof.root, "dsurf.log"), "utf8")), "its cookies were deleted");
  // The page loaded again, so dsurf asks about it again.
  again = null;
  await ready("no secure connection"); await press("Open anyway");
  await until("the page again", 10, () => again !== null);
  check(again === "", `the site sees no old cookie ${again}`);
} catch (e) {
  console.log(String(e.stack || e)); process.exitCode = 1;
  console.log("tabs:", await d.tabs().catch(() => "?"), "\nseen:", seen.slice(-12), "\n" + readFileSync(join(prof.root, "dsurf.log"), "utf8").split("\n").slice(-12).join("\n"));
} finally { d.kill(); server.close(); server.closeAllConnections(); }
