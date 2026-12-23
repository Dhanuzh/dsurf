// Fills a profile with an old dsurf, opens it with a new one and checks that
// nothing is lost.
//   node tools/update-test.mjs <new dsurf.exe> <old dsurf.exe>...
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { Dsurf, profile, pages, until, sleep, readJson, check } from "./drive.mjs";

const [now, ...olds] = process.argv.slice(2);
const site = await pages();

async function one(old) {
  const name = old.match(/\d+\.\d+\.\d+/)?.[0] ?? old;
  const prof = profile({ search_engine: "duckduckgo", archive_after_hours: 48 });
  const def = join(prof.dir, "Default");
  let d = await Dsurf.start(old, prof, `${site.url}/one`);
  const shown = async (who, w) => { const t = (await who.tabs()).join("\n") + "\n"; return w.every((x) => t.includes(`${x}\n`)); };
  await d.cmd("bookmark_toggle");
  await d.cmd("toggle_pin");
  for (const p of ["two", "three", "four"]) {
    await d.cmd("navigate", { text: `${site.url}/${p}`, new_tab: true });
    await until(p, 15, () => shown(d, [`/${p}`]));
  }
  await d.cmd("bookmark_toggle");
  await d.cmd("note_save", { name: "Plans", text: "# Plans\n\nÜber café, 日本 and 🙂" });
  await d.cmd("note_save", { name: "Work/Budget", folder: "Work", text: "Budget 42" });
  await d.cmd("task_add", { text: "call Anna tomorrow 3pm" });
  await d.cmd("task_add", { text: "buy milk" });
  await d.cmd("pref_set", { patch: { search_engine: "brave" } });
  await sleep(4000);
  await d.quit();
  const get = (f) => (existsSync(join(def, f)) ? readFileSync(join(def, f), "utf8") : "");
  const before = { tasks: readJson(def, "dsurf-tasks.json").length ?? 0, prefs: readJson(prof.dir, "prefs.json") };

  d = await Dsurf.start(now, prof, "");
  try { await until("tabs", 20, () => shown(d, ["/one", "/two", "/three", "/four"])); check(true, `${name}: 4 tabs`); }
  catch { check(false, `${name}: tabs, got ${JSON.stringify(await d.tabs())}`); }
  const pinned = await d.side("[...document.querySelectorAll('.tab')].some((t) => t.innerText.includes('/one') && t.closest('#pinned, .pinned, [id*=pin], [class*=pin]'))");
  check(pinned, `${name}: the pinned tab is still pinned`);
  // Saving with the new version must keep it all too.
  await d.cmd("task_add", { text: "added later" });
  await d.cmd("pref_set", { patch: { meeting_notice: 10 } });
  await sleep(2500);
  await d.quit();

  const marks = get("dsurf-bookmarks.json");
  check(marks.includes("/one") && marks.includes("/four"), `${name}: bookmarks`);
  const hist = get("dsurf-history.json");
  check(["/one", "/two", "/three", "/four"].every((p) => hist.includes(`${site.url}${p}`)), `${name}: history`);
  const tasks = get("dsurf-tasks.json");
  check(["Anna", "buy milk", "added later"].every((t) => tasks.includes(t)), `${name}: tasks (${before.tasks} before)`);
  check(readFileSync(join(prof.notes, "Plans.md"), "utf8").includes("日本 and 🙂") && readFileSync(join(prof.notes, "Work", "Budget.md"), "utf8").includes("42"), `${name}: notes`);
  const prefs = readJson(prof.dir, "prefs.json");
  const gone = Object.keys(before.prefs).filter((k) => k !== "seen_version" && JSON.stringify(prefs[k]) !== JSON.stringify(before.prefs[k]));
  check(prefs.search_engine === "brave" && prefs.archive_after_hours === 48 && prefs.meeting_notice === 10, `${name}: settings`);
  if (gone.length) console.log(`     settings that changed or went: ${gone.map((k) => `${k}: ${JSON.stringify(before.prefs[k])} -> ${JSON.stringify(prefs[k])}`).join("; ")}`);
  console.log(`     ${prof.root}`);
}
for (const o of olds) await one(o).catch((e) => check(false, `${o}: ${e.message}`));
site.close();
console.log(process.exitCode ? "FAILED" : "PASS");
process.exit(process.exitCode ?? 0);
