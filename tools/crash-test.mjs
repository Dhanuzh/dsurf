// Ends dsurf by force at random moments while it saves, starts it again and
// checks that tabs, notes, tasks and settings are all there and readable.
//   node tools/crash-test.mjs <dsurf.exe> [rounds]
// Commands wait in line, so a note on disk means everything sent before it was
// carried out too: notes, tasks and settings must all have survived then. The
// list of open tabs is saved every 2 s, so tabs get GRACE ms.
import { readdirSync, readFileSync, existsSync } from "node:fs";
import { join } from "node:path";
import { Dsurf, profile, pages, until, sleep, readJson, check } from "./drive.mjs";

const [exe, rounds = "5"] = process.argv.slice(2);
const GRACE = 3500;
const site = await pages();
const prof = profile();
const def = join(prof.dir, "Default");
const file = (n) => join(prof.notes, `Crash ${n}.md`);
const text = (n) => `# Crash ${n}\n\n${`Line of note ${n}. `.repeat(400)}\nend ${n}`;
const notes = new Map(), tasks = new Map(), tabs = new Map();
let n = 0, lost = 0, setting = 12;

// What was finished in time; the rest may be there or not, and is forgotten.
function kept(m, before) { for (const [k, at] of m) if (at > before) m.delete(k); return [...m.keys()]; }
function jsonFiles(dir) {
  return readdirSync(dir, { withFileTypes: true }).filter((f) => f.isFile() && f.name.endsWith(".json")).map((f) => join(dir, f.name));
}

for (let r = 1; r <= +rounds; r++) {
  const d = await Dsurf.start(exe, prof, r === 1 ? `${site.url}/first` : "");
  let stop = false, end = 0;
  const busy = (async () => {
    while (!stop) {
      n++;
      const k = n;
      try {
        if (k % 4 === 0) await d.cmd("navigate", { text: `${site.url}/tab-${k}`, new_tab: true });
        await d.cmd("task_add", { text: `crash task ${k} end` });
        await d.cmd("pref_set", { patch: { archive_after_hours: 12 + (k % 100) } });
        await d.cmd("note_save", { name: `Crash ${k}`, text: text(k) });
        await until("the note", 10, () => stop || (existsSync(file(k)) && readFileSync(file(k), "utf8") === text(k)));
        if (!stop) { const at = Date.now(); notes.set(k, at); tasks.set(k, at); setting = 12 + (k % 100); if (k % 4 === 0) tabs.set(k, at); }
      } catch { if (!stop) await sleep(50); }
    }
  })();
  await sleep(6000 + Math.random() * 4000);
  end = Date.now();
  d.kill(); stop = true;
  await busy; await sleep(700);
  const okNotes = kept(notes, end), okTasks = kept(tasks, end), okTabs = kept(tabs, end - GRACE);

  for (const f of [...jsonFiles(prof.dir), ...(existsSync(def) ? jsonFiles(def) : [])]) {
    try { JSON.parse(readFileSync(f, "utf8")); } catch (e) { lost++; check(false, `round ${r}: ${f} is broken: ${e.message}`); }
  }
  for (const k of okNotes) if (!existsSync(file(k)) || readFileSync(file(k), "utf8") !== text(k)) { lost++; check(false, `round ${r}: note ${k}`); }
  // Never half a note, not even the last one.
  for (const f of readdirSync(prof.notes).filter((f) => /^Crash \d+\.md$/.test(f))) {
    const k = +f.match(/\d+/)[0];
    if (readFileSync(join(prof.notes, f), "utf8") !== text(k)) { lost++; check(false, `round ${r}: half a note ${f}`); }
  }
  const saved = JSON.stringify(readJson(def, "dsurf-tasks.json"));
  for (const k of okTasks) if (!saved.includes(`crash task ${k} end`)) { lost++; check(false, `round ${r}: task ${k}`); }
  const p = readJson(prof.dir, "prefs.json");
  const next = 12 + (n % 100);
  if (![setting, next].includes(p.archive_after_hours) || p.auto_update !== false) { lost++; check(false, `round ${r}: settings`); }
  check(lost === 0, `round ${r}: ${okNotes.length} notes, ${okTasks.length} tasks, settings`);

  // The tabs, as dsurf shows them after the next start.
  const again = await Dsurf.start(exe, prof, "");
  const want = okTabs.map((k) => `/tab-${k}`);
  try {
    await until("tabs back", 15, async () => { const s = (await again.tabs()).join("\n") + "\n"; return want.every((w) => s.includes(`${w}\n`)); });
    check(true, `round ${r}: ${want.length} tabs came back`);
  } catch { lost++; check(false, `round ${r}: tabs; wanted ${want}, got ${await again.tabs()}`); }
  await again.quit();
  if (/cannot save/.test(readFileSync(join(prof.root, "dsurf.log"), "utf8"))) { lost++; check(false, `round ${r}: dsurf.log has a failed save`); }
}
site.close();
console.log(`${lost ? "FAILED" : "PASS"}: ${prof.root}`);
process.exit(lost ? 1 : 0);
