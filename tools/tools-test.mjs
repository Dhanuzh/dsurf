// Highlights, search in open tabs, offline articles, filling in details,
// sound volume, screenshots, download folders, meeting notes and the day's
// summary, in a throwaway dsurf. node tools/tools-test.mjs <dsurf.exe>
import { createServer } from "node:http";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { Dsurf, check, profile, sleep, until } from "./drive.mjs";

const words = "Rivers carry water from the hills to the sea, and towns grew where boats could stop. ".repeat(8);
const PAGES = {
  "/article": `<title>Rivers</title><article><h1>Rivers and towns</h1><p id=one>First   the <b>quick brown</b> fox. ${words}</p><p>${words}</p><h2>Boats</h2><p>${words} zebrafish</p><img src=x onerror="top.bad=1"></article>`,
  "/form": `<title>Form</title><form><label>Full name <input name=n1></label><input type=email name=mail><input name=zip placeholder="PIN code"><input name=username><input name=cc autocomplete=cc-number><input name=city style="position:absolute;left:-999px"><input name=company value=Kept><select name=country><option>-<option>India</select></form>`,
  "/sound": `<title>Sound</title><video id=v></video>`,
  "/secret": "<title>Secret</title><p>A zebrafish lives here, in secret.</p>",
  "/other": `<title>Other</title><p>A zebrafish lives here. Zebrafish again.</p>`,
};
const asked = [];
const server = createServer((q, r) => {
  asked.push(q.url);
  if (q.url.startsWith("/dl/")) { r.setHeader("content-disposition", `attachment; filename=${q.url.slice(4)}`); return r.end("x"); }
  r.setHeader("content-type", "text/html"); r.end(PAGES[q.url] || "<title>x</title>");
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const base = `http://127.0.0.1:${server.address().port}`;
const prof = profile({ start_page: false, download_sort: "type", details: { name: "Asha Test", email: "a@example.com", zip: "600001", city: "Chennai", country: "India", company: "New" } });
const log = () => readFileSync(join(prof.root, "dsurf.log"), "utf8");
const d = await Dsurf.start(process.argv[2], prof, `${base}/article`, "--remote-allow-origins=*");
// The web pages run in their own WebView2, with its own DevTools port.
const pagePort = await until("the page's DevTools port", 20, () => readFileSync(join(prof.dir, "Default", "EBWebView", "DevToolsActivePort"), "utf8").split("\n")[0].trim());
const inPage = async (part, expression) => (await d.call(part, "Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true }, pagePort)).result.value;
const go = async (path, new_tab = false) => { await d.cmd("navigate", { text: base + path, new_tab }); await until(path, 10, () => inPage(path, "document.readyState === 'complete'")); await sleep(500); };
const side = (t) => until(`"${t}" in the sidebar`, 6, async () => (await d.side("document.body.innerText")).includes(t));
const step = async (name, f) => { try { await f(); } catch (e) { check(false, `${name}: ${e.message}`); } };
try {
  await sleep(1200);
  await step("highlights", async () => {
    const pick = `(() => { const r = document.createRange(); r.setStart(one.firstChild, 3); r.setEnd(one.lastChild, 4); const s = getSelection(); s.removeAllRanges(); s.addRange(r); return s.toString(); })()`;
    await inPage("/article", pick);
    await d.cmd("highlight"); await side("1 highlight");
    check((await inPage("/article", "[...CSS.highlights.get('dsurf')].map(String).join()")).replace(/\s+/g, " ").includes("the quick brown fox"), "a selection across bold text is highlighted");
    await go("/other"); await go("/article"); await side("1 highlight");
    check(await until("the highlight", 5, () => inPage("/article", "CSS.highlights.get('dsurf')?.size === 1")), "it is back on the next visit");
    await inPage("/article", pick); await d.cmd("highlight");
    await until("no highlight", 5, async () => !(await d.side("!!document.getElementById('page-marks')")));
    check(!(await inPage("/article", "CSS.highlights.has('dsurf')")), "highlighting it again removes it");
  });
  await step("offline article", async () => {
    await d.cmd("read_later");
    const dir = join(prof.dir, "Default", "dsurf-reading");
    await until("the saved article", 8, () => existsSync(dir) && readdirSync(dir).length === 1);
    await d.cmd("article_open", { url: base + "/article" });
    const text = await until("the article page", 8, () => d.eval("article.html", "document.querySelector('.reading p') && document.body.innerText"));
    check(text.includes("quick brown fox") && text.includes("Boats"), "the article reads without the site");
    check(await d.eval("article.html", "!document.querySelector('.reading img') && !window.bad"), "nothing of the site's own markup is in it");
    await d.cmd("page_tab_close", { page: "article.html" });
  });
  await go("/other", true);
  await step("find in tabs", async () => {
    await d.cmd("find_tabs_page"); await until("the library", 8, () => d.eval("library.html", "!!document.querySelector('.q')"));
    await d.cmd("find_tabs", { text: "zebraFISH" });
    const n = await until("both tabs", 6, async () => { const v = await d.eval("library.html", "[...document.querySelectorAll('.hit .n')].map((x) => x.textContent)"); return v.length === 2 && v; });
    check(n.join() === "2,1", "words are found in both open tabs");
    await d.cmd("page_tab_close", { page: "library.html" });
  });
  await step("fill in", async () => {
    await go("/form"); await d.cmd("fill_details"); await side("Filled 4 fields");
    const v = await inPage("/form", "JSON.stringify(Object.fromEntries(new FormData(document.forms[0])))");
    check(v === JSON.stringify({ n1: "Asha Test", mail: "a@example.com", zip: "600001", username: "", cc: "", city: "", company: "Kept", country: "India" }), `only the right empty, visible fields are filled ${v}`);
  });
  await step("volume", async () => {
    await go("/sound");
    const id = await d.side("Number(document.querySelector('.tab.active').dataset.id)");
    await d.cmd("sound_volume", { tab: id, volume: 30 }); await sleep(300);
    check((await inPage("/sound", "v.volume")) === 0.3, "a tab can be turned down");
    await inPage("/sound", "v.volume = 1"); await sleep(200);
    check((await inPage("/sound", "v.volume")) === 0.3, "it stays down when the site turns it up");
    await d.cmd("sound_volume", { tab: id, volume: 100 }); await sleep(300);
    check((await inPage("/sound", "v.volume")) === 1, "and comes back");
  });
  await step("downloads", async () => {
    await d.cmd("navigate", { text: `${base}/dl/pic.png` });
    await until("Pictures/pic.png", 10, () => existsSync(join(prof.root, "downloads", "Pictures", "pic.png")));
    check(true, "a picture is saved in Pictures");
  });
  await step("screenshot", async () => {
    await go("/other"); await d.cmd("screenshot_edit");
    await until("the picture", 10, () => d.eval("shot.html", "document.querySelector('canvas')?.width > 300"));
    const drawn = await d.eval("shot.html", `(async () => { const c = document.querySelector("canvas"), b = c.getBoundingClientRect(), ev = (t, x, y) => c.dispatchEvent(new PointerEvent(t, { bubbles: true, pointerId: 1, clientX: b.left + x, clientY: b.top + y }));
      c.setPointerCapture = () => {}; const px = () => c.getContext("2d").getImageData(0, 0, c.width, c.height).data.reduce((a, v, i) => (a * 31 + v) >>> 0, 7), was = px(), out = [];
      const press = (t) => [...document.querySelectorAll("button")].find((x) => x.innerText.trim() === t).click(), wait = () => new Promise((r) => setTimeout(r, 60));
      for (const t of ["Arrow", "Blur", "Cut out"]) { press(t); await wait(); const w = c.width; ev("pointerdown", 20, 20); ev("pointermove", 200, 120); ev("pointerup", 200, 120); await wait(); out.push(t === "Cut out" ? c.width < w : px() !== was); }
      press("Save"); return out.join(); })()`);
    check(drawn === "true,true,true", `arrow, blur and cut work (${drawn})`);
    await until("the saved picture", 10, () => readdirSync(join(prof.root, "downloads")).some((f) => /^Screenshot.*png$/.test(f)));
    check(true, "the edited picture is saved");
    await d.cmd("page_tab_close", { page: "shot.html" });
  });
  await step("meeting note", async () => {
    await d.cmd("meeting_join", { url: "https://example.invalid/meet", title: "Plan: Q1 / team", day: "2027-01-04", when: "Monday, 10:00", place: "Room 4", people: ["A", "B"] });
    const dir = join(prof.root, "notes", "Meetings");
    const f = await until("the note", 8, () => existsSync(dir) && readdirSync(dir)[0]);
    const t = readFileSync(join(dir, f), "utf8");
    check(f.startsWith("2027-01-04 Plan") && t.includes("**People:** A, B") && t.includes("https://example.invalid/meet"), `joining starts a note (${f})`);
  });
  await step("your day", async () => {
    await d.cmd("day_page");
    const t = await until("the day", 8, () => d.eval("day.html", "document.querySelector('section') && document.body.textContent"));
    check(/Done today/.test(t) && /still open/.test(t) && /Tomorrow/.test(t), "the day page shows its parts");
  });
  await step("languages", async () => {
    await d.cmd("pref_set", { patch: { language: "ta" } });
    await until("Tamil", 6, () => d.eval("day.html", "document.querySelector('h1').textContent === 'உங்கள் நாள்'"));
    check(await d.side("[...document.querySelectorAll('.tab')].every((t) => !/[\\u0B80-\\u0BFF]/.test(t.innerText))"), "dsurf's words change, tab names do not");
    await d.cmd("pref_set", { patch: { language: "" } });
    await until("English", 6, () => d.eval("day.html", "document.querySelector('h1').textContent === 'Your day'"));
    check(true, "and back to English");
  });
  await step("private window", async () => {
    // Last: from here on there are two sidebars.
    await d.cmd("find_tabs_page"); await until("the library", 8, () => d.eval("library.html", "!!document.querySelector('.q')"));
    await d.cmd("new_private_window", { url: base + "/secret" });
    await until("the private page", 12, () => asked.includes("/secret")); await sleep(1500);
    const find = async (t) => { await d.eval("library.html", `(() => { const q = document.querySelector(".q"); q.value = ${JSON.stringify(t)}; q.dispatchEvent(new Event("input", { bubbles: true })); })()`); await sleep(1500); return d.eval("library.html", "document.querySelectorAll('.hit').length"); };
    const plain = await find("again"), secret = await find("in secret");
    check(plain === 1 && secret === 0, `an ordinary tab is found, a private window's is not (${plain}, ${secret})`);
  });
  const bad = log().split("\n").filter((l) => /ui_error|unknown UI command|panicked/i.test(l));
  check(!bad.length, `no script errors ${bad.slice(0, 3).join(" | ").slice(0, 400)}`);
} catch (e) { check(false, String(e.stack || e)); } finally { d.kill(); server.closeAllConnections(); server.close(); }
