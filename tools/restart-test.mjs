// Ends dsurf by force and starts it again at once, over and over: it must
// always come up, even while the old web view processes are still going away.
//   node tools/restart-test.mjs <dsurf.exe> [times]
import { Dsurf, profile, pages, sleep } from "./drive.mjs";
const [exe, times = "8"] = process.argv.slice(2);
const site = await pages(), prof = profile();
let bad = 0; const took = [];
for (let i = 0; i < +times; i++) {
  const t = Date.now();
  try {
    const d = await Dsurf.start(exe, prof, i ? "" : `${site.url}/a`);
    took.push(Date.now() - t); await sleep(Math.random() * 1500); d.kill();
  } catch (e) { bad++; console.log(`start ${i + 1}: ${e.message}`); }
}
console.log(`${bad ? "FAILED" : "PASS"}: ${took.length} of ${times} starts, ms: ${took.join(" ")}`);
process.exit(bad ? 1 : 0);
