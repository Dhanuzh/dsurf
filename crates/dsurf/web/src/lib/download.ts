// How a running download is doing: percent, speed and time left, from the
// numbers dsurf sends about twice a second.
import { size } from "./util";

type Row = { id: number; received: number; total: number; paused?: boolean };
const seen = new Map<number, { t: number; r: number; rate: number }>();

/** Bytes per second, smoothed. */
function rate(d: Row): number {
  const now = Date.now();
  const p = seen.get(d.id);
  if (!p || d.paused || d.received < p.r) {
    seen.set(d.id, { t: now, r: d.received, rate: d.paused && p ? p.rate : 0 });
    return 0;
  }
  // Drawn again without news: the same speed, until news is long overdue.
  if (d.received === p.r) return now - p.t > 5000 ? 0 : p.rate;
  if (now - p.t < 300) return p.rate;
  const last = ((d.received - p.r) * 1000) / (now - p.t);
  const r = p.rate ? last * 0.4 + p.rate * 0.6 : last;
  seen.set(d.id, { t: now, r: d.received, rate: r });
  return r;
}
function left(sec: number): string {
  if (!isFinite(sec) || sec <= 0) return "";
  return sec < 60 ? `${Math.ceil(sec)} s left` : sec < 3600 ? `${Math.ceil(sec / 60)} min left` : `${(sec / 3600).toFixed(1)} h left`;
}
/** 0–100, or null when the site does not say how big the file is. */
export function percent(d: Row): number | null {
  return d.total > 0 ? Math.min(100, Math.floor((100 * d.received) / d.total)) : null;
}
/** "42% · 3.1 MB/s · 12 s left"; `long` adds how much has arrived. */
export function progress(d: Row, long = false): string {
  const r = rate(d);
  const pct = percent(d);
  const got = size(d.received) || "0 B";
  const how = pct === null ? got : long ? `${got} of ${size(d.total)} · ${pct}%` : `${pct}%`;
  if (d.paused) return `${how} · Paused`;
  return [how, r > 0 && `${size(r)}/s`, r > 0 && pct !== null && left((d.total - d.received) / r)].filter(Boolean).join(" · ");
}
