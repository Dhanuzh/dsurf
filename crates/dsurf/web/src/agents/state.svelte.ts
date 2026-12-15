// eslint-disable-next-line @typescript-eslint/no-explicit-any
export type Json = any;

// Agent types: one agent, different instructions. The prefix is part of the
// goal the model sees, so a run can be retried exactly as it was.
export const TYPES: [string, string, string, string, string][] = [
  ["general", "General", "sparkle", "", "What should the agent do?"],
  ["browse", "Browser", "cursor-click", "Use the browser to do this: ", "Sign up for the newsletter on this site"],
  ["research", "Research", "flask", "Research this across several reliable sources. Open the relevant pages, then answer with the key findings and the URLs you used. Topic: ", "The best Rust crates for browser automation"],
  ["extract", "Extract", "database", "Extract the requested information from the page as a Markdown table, using only data shown on the page. Request: ", "All plan names, prices and limits"],
  ["compare", "Compare", "scales", "Compare the following. Look at each one, then answer with a Markdown comparison table and a short recommendation. Compare: ", "Tauri, Electron and Wails for desktop apps"],
  ["write", "Writing", "pen-nib", "Collect what you need from the page, then write the following: ", "A short summary of this article for my team"],
];
export function typeOf(goal: string): [(typeof TYPES)[number], string] {
  for (const t of TYPES) if (t[3] && goal.startsWith(t[3])) return [t, goal.slice(t[3].length)];
  return [TYPES[0], goal];
}
export const KIND: Record<string, [string, string]> = { task: ["Task", "robot"], schedule: ["Scheduled", "timer"], work: ["Work canvas", "briefcase"] };
export const STATUS: Record<string, [string, string, string]> = {
  running: ["Running", "spinner-gap", "run"],
  paused: ["Paused", "pause", "pause"],
  approval: ["Needs your OK", "hand-palm", "warn"],
  done: ["Done", "check-circle", "ok"],
  failed: ["Failed", "x-circle", "bad"],
  stopped: ["Stopped", "stop", "muted"],
};
export function statusOf(t: Json): string {
  if (t.approval) return "approval";
  if (t.status === "running" && t.paused) return "paused";
  return t.status;
}

class Agents {
  /** The agent part of the browser state: tasks, schedules, the panel's run. */
  S = $state.raw<Json>(null);
  /** Finished runs, the action log and the model (dsurf.agents). */
  A = $state.raw<Json>(null);
  tab = $state("overview");
  filter = $state("all");
  q = $state("");
  /** Expanded task ids. */
  open = $state<Record<string, boolean>>({});
  draft = $state({ goal: "", url: "", type: "general" });
  switched = $state(0);
  toast = $state("");
  /** Clock for running times. */
  now = $state(Date.now() / 1000);

  get live(): Json[] { return (this.S && this.S.tasks) || []; }
  get running(): Json[] { return this.live.filter((t) => t.status === "running"); }
  /** Finished runs: saved history, plus finished live ones not saved yet. */
  get history(): Json[] {
    const saved: Json[] = (this.A && this.A.history) || [];
    const ids = new Set(saved.map((t) => t.id));
    return [...this.live.filter((t) => t.status !== "running" && !ids.has(t.id)), ...saved];
  }
}
export const ag = new Agents();

export function host(url: string): string { try { return new URL(url).hostname.replace(/^www\./, ""); } catch { return ""; } }
export function ago(secs: number): string {
  const d = Math.max(0, Date.now() / 1000 - secs);
  if (d < 60) return "just now";
  if (d < 3600) return `${Math.floor(d / 60)} min ago`;
  if (d < 86400) return `${Math.floor(d / 3600)} h ago`;
  return new Date(secs * 1000).toLocaleDateString(undefined, { month: "short", day: "numeric" });
}
export function dur(a: number, b?: number): string {
  const s = Math.max(0, Math.round((b || ag.now) - a));
  if (s < 60) return `${s}s`;
  if (s < 3600) return `${Math.floor(s / 60)}m ${s % 60}s`;
  return `${Math.floor(s / 3600)}h ${Math.floor((s % 3600) / 60)}m`;
}
let toastTimer = 0;
export function toast(t: string): void {
  ag.toast = t;
  clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => (ag.toast = ""), 2200);
}
export function switchTab(id: string): void { ag.tab = id; ag.switched++; }
