// Several tabs picked in the sidebar, Undo, pasted links, Tab search of your
// own and the switch that turns AI off, in a throwaway dsurf.
// node tools/tabs-test.mjs <dsurf.exe>
import { Dsurf, check, pages, profile, readJson, sleep, until } from "./drive.mjs";

const web = await pages();
const prof = profile({ start_page: true });
const d = await Dsurf.start(process.argv[2], prof, `${web.url}/t0`);
const step = async (name, f) => { try { await f(); } catch (e) { check(false, `${name}: ${e.message}`); } };
const row = (t) => `[...document.querySelectorAll('.tab')].find((x) => x.innerText.includes('${t}'))`;
const click = (t, how = "{}") => d.side(`(() => { const r = ${row(t)}; (r.querySelector('.title') || r).dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, ...${how} })); return true; })()`);
const key = (k, how = "{}") => d.side(`(document.activeElement || document.body).dispatchEvent(new KeyboardEvent('keydown', { key: '${k}', bubbles: true, cancelable: true, ...${how} }))`);
const picked = () => d.side("document.querySelectorAll('.tab.picked').length");
const count = (part = "Page /t") => d.side(`[...document.querySelectorAll('.tab')].filter((x) => x.innerText.includes('${part}')).length`);
const floatEval = (js) => d.eval("float.html", js);
const paste = (part, field, text) => d.eval(part, `(() => { const f = document.querySelector('${field}'); f.focus(); const c = new DataTransfer(); c.setData('text/plain', ${JSON.stringify(text)}); f.dispatchEvent(new ClipboardEvent('paste', { clipboardData: c, bubbles: true, cancelable: true })); return f.value; })()`);
try {
  for (const n of [1, 2, 3, 4, 5]) { await d.cmd("navigate", { text: `${web.url}/t${n}`, new_tab: true }); await until(`tab ${n}`, 10, async () => (await count()) === n + 1); }
  await step("picking", async () => {
    await click("/t1", "{ ctrlKey: true }"); await sleep(200);
    check((await picked()) === 2, "Ctrl+click picks the tab and the one in front");
    await click("/t3", "{ ctrlKey: true }"); await click("/t3", "{ ctrlKey: true }"); await sleep(200);
    check((await picked()) === 2, "a second Ctrl+click takes it out again");
    await key("Escape"); await sleep(150);
    check((await picked()) === 0, "Esc drops the choice");
    await click("/t1", "{ ctrlKey: true }"); await key("Escape"); await sleep(100);
    await click("/t2"); await until("t2 in front", 6, () => d.side(`${row("/t2")}.classList.contains('active')`));
    await click("/t4", "{ shiftKey: true }"); await sleep(200);
    check((await picked()) === 3, "Shift+click picks all between");
    const bar = await d.side("document.getElementById('picked')?.innerText || ''");
    check(/3 tabs/.test(bar), `the bar says how many (${bar.replace(/\s+/g, " ")})`);
  });
  await step("closing and undo", async () => {
    await key("Delete"); await until("three closed", 8, async () => (await count()) === 3);
    check((await picked()) === 0, "Delete closes the picked tabs");
    await until("Undo offered", 5, () => d.side("/Undo/.test(document.getElementById('toast')?.innerText || '')"));
    await d.side("[...document.querySelectorAll('#toast button')].find((b) => /Undo/.test(b.innerText)).click()");
    await until("three back", 12, async () => (await count()) === 6);
    const order = (await d.tabs()).filter((t) => /\/t\d/.test(t)).map((t) => t.match(/\/t(\d)/)[1]).join("");
    check([...order].sort().join("") === "012345" && /2.?3.?4|4.?3.?2/.test(order), `Undo brings them back in place (${order})`);
  });
  await step("menu", async () => {
    await click("/t0"); await sleep(300);
    await click("/t1", "{ ctrlKey: true }"); await sleep(150);
    await d.side(`${row("/t1")}.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 60, clientY: 200 }))`);
    const t = await until("the menu", 6, async () => {
      for (const p of ["menu.html", "index.html"]) { try { const x = await d.eval(p, "document.body.innerText"); if (/Close 2 tabs/.test(x)) return x; } catch {} }
      return "";
    });
    check(/2 tabs/.test(t) && /new folder/i.test(t) && /Show side by side/.test(t) && /Copy links/.test(t), "right-click on picked tabs offers what fits all of them");
    await key("Escape"); await key("Escape"); await sleep(200);
  });
  await step("links in the command bar", async () => {
    await d.cmd("palette", {}); await until("the bar", 8, () => floatEval("!!document.querySelector('#q')")); await sleep(500);
    const v = await paste("float.html", "#q", `see ${web.url}/x1 and (${web.url}/x2), also [x](${web.url}/x3).`);
    check(v === "3 links", `pasted text is read as links (${v})`);
    check(/Open 3 links/.test(await floatEval("document.body.innerText")), "it offers to open them");
    await floatEval("document.querySelector('#q').dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }))");
    await until("three links open", 12, async () => (await count("Page /x")) === 3);
    check(true, "Enter opens all three");
  });
  await step("links on the Start page", async () => {
    await d.cmd("new_tab"); await until("the Start page", 10, () => d.eval("start.html", "!!document.querySelector('input')")); await sleep(600);
    const field = await d.eval("start.html", "document.querySelector('#q') ? '#q' : 'input'");
    const v = await paste("start.html", field, `${web.url}/y1\n${web.url}/y2`);
    check(v === "2 links", `the Start field reads them too (${v})`);
  });
  await step("Tab search", async () => {
    await d.cmd("pref_set", { patch: { site_searches: [{ name: "Docs", key: "dd", url: `${web.url}/find?q={q}` }] } });
    await d.cmd("palette", {}); await sleep(900);
    await floatEval(`(() => { const f = document.querySelector('#q'); f.value = 'dd'; f.dispatchEvent(new Event('input', { bubbles: true })); f.dispatchEvent(new KeyboardEvent('keydown', { key: 'Tab', bubbles: true, cancelable: true })); })()`);
    const hint = await until("the site chip", 6, () => floatEval("/Docs/.test(document.body.innerText + document.querySelector('#q').placeholder)"));
    await floatEval(`(() => { const f = document.querySelector('#q'); f.value = 'two words'; f.dispatchEvent(new Event('input', { bubbles: true })); f.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true })); })()`);
    await until("the search page", 10, async () => (await count("find?q=two%20words")) === 1);
    check(hint, "your own word and Tab search that site");
  });
  await step("AI off", async () => {
    const shown = () => d.side("[...document.querySelectorAll('#agent-toggle, #agents-btn, #modes')].filter((x) => x.offsetParent).length");
    const before = await shown();
    await d.cmd("pref_set", { patch: { ai_off: true } });
    await until("its buttons gone", 6, async () => (await shown()) === 0);
    check(before >= 2, `the AI buttons (${before}) are gone`);
    await d.cmd("open_agents"); await sleep(600);
    check(!(await d.targets()).some((t) => t.url.includes("agents.html")), "its pages do not open");
    await d.cmd("palette", {}); await sleep(700);
    const text = await floatEval(`(async () => { const f = document.querySelector('#q'); const out = []; for (const w of ['summarize', 'agent', 'what is a river']) { f.value = w; f.dispatchEvent(new Event('input', { bubbles: true })); await new Promise((r) => setTimeout(r, 250)); out.push(document.body.innerText); } return out.join('\\n'); })()`);
    check(!/Ask the agent|Summarize this page|Agent Center|Agent panel/i.test(text), "the command bar offers none of it");
    await d.cmd("float_close");
    await d.cmd("pref_set", { patch: { ai_off: false } });
    await until("back again", 6, async () => (await shown()) === before);
    check(readJson(prof.dir, "prefs.json").ai_off === false, "one switch brings it back");
  });
} catch (e) { check(false, String(e.stack || e)); } finally { d.kill(); web.close(); }
