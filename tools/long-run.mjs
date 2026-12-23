// Uses a throwaway dsurf for a long time, as a busy day does (tabs open and
// close, pages change, panels show and hide), and writes down its memory and
// handles every few minutes. Growth after the first quarter is a leak.
//   node tools/long-run.mjs <dsurf.exe> [minutes] [tabs]
import { execFileSync } from "node:child_process";
import { appendFileSync, writeFileSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { Dsurf, profile, pages, sleep } from "./drive.mjs";

const [exe, minutes = "60", tabs = "15"] = process.argv.slice(2);
const site = await pages();
const prof = profile();
const log = join(prof.root, "long-run.csv");
writeFileSync(log, "minute,rounds,processes,private_mb,dsurf_mb,ui_mb,pages_mb,handles\n");
console.log(log);
const d = await Dsurf.start(exe, prof, `${site.url}/home`);
const start = Date.now(), end = start + minutes * 60000;

function sample(rounds) {
  const ps = `$a=Get-CimInstance Win32_Process | Where-Object { $_.ProcessId -eq ${d.proc.pid} -or $_.CommandLine -like '*${prof.root.split("\\").pop()}*' };
    $a | ForEach-Object { $p=Get-Process -Id $_.ProcessId -ErrorAction SilentlyContinue; if ($p -and $_.Name -ne 'powershell.exe') { $k = if ($_.Name -eq 'dsurf.exe') {'app'} elseif ($_.CommandLine -match 'profile\\\\+UI') {'ui'} else {'page'}; "$k $($p.PrivateMemorySize64) $($p.HandleCount)" } }`;
  const rows = execFileSync("powershell.exe", ["-NoProfile", "-Command", ps], { encoding: "utf8" }).trim().split(/\r?\n/).map((l) => l.split(" "));
  const mb = (k) => Math.round(rows.filter((r) => !k || r[0] === k).reduce((s, r) => s + +r[1], 0) / 1048576);
  const line = [((Date.now() - start) / 60000).toFixed(1), rounds, rows.length, mb(), mb("app"), mb("ui"), mb("page"), rows.reduce((s, r) => s + +r[2], 0)].join();
  appendFileSync(log, line + "\n"); console.log(line);
}
try {
  for (let i = 1; i < +tabs; i++) { await d.cmd("navigate", { text: `${site.url}/keep-${i}`, new_tab: true }); await sleep(700); }
  await sleep(8000);
  sample(0);
  let n = 0, next = Date.now() + 120000;
  while (Date.now() < end) {
    n++;
    // One round leaves dsurf as it was: the same tabs, nothing open.
    await d.cmd("navigate", { text: `${site.url}/round-${n}`, new_tab: true }); await sleep(900);
    await d.cmd("navigate", { text: `${site.url}/again-${n}` }); await sleep(600);
    await d.cmd("open_settings"); await sleep(900);
    await d.cmd("close_tab"); await sleep(400);
    await d.cmd("palette"); await sleep(500);
    await d.cmd("float_close"); await sleep(300);
    await d.cmd("open_hub"); await sleep(500);
    await d.cmd("dock_close"); await sleep(300);
    await d.cmd("close_tab"); await sleep(700);
    if (Date.now() > next) { next += Math.max(120000, minutes * 60000 / 30); await sleep(3000); sample(n); }
  }
  sample(n);
  console.log(`tabs at the end: ${(await d.tabs()).length}`);
} finally { d.kill(); site.close(); }
const rows = readFileSync(log, "utf8").trim().split("\n").slice(1).map((l) => l.split(",").map(Number));
const q = rows[Math.floor(rows.length / 4)], z = rows.at(-1);
console.log(`after the first quarter: ${q[3]} MB, ${q[7]} handles; at the end: ${z[3]} MB, ${z[7]} handles, ${z[1] - q[1]} rounds later`);
process.exit(0);
