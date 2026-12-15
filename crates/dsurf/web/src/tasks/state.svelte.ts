import { api } from "../lib/bridge";
import { loadJson } from "../lib/util";

// eslint-disable-next-line @typescript-eslint/no-explicit-any
export type Json = any;
export type Task = Json;
export type MenuItem = [string, () => void];

const LS = "dsurf.tasks.view";
const saved = (loadJson(LS) || {}) as { view?: string; scope?: string; sort?: string; compact?: boolean };

export function day0(d: Date): Date { return new Date(d.getFullYear(), d.getMonth(), d.getDate()); }
export function startOfWeek(d: Date): Date { const x = day0(d); x.setDate(x.getDate() - ((x.getDay() + 6) % 7)); return x; }

class Tasks {
  /** Tasks and lists (dsurf.hub); edited in place as you change them. */
  H = $state<Json>(null);
  /** list | week */
  view = $state(saved.view || "list");
  /** today|upcoming|all|overdue|done|list:<name>|tag:<t> */
  scope = $state(saved.scope || "today");
  /** smart|due|priority|manual|created */
  sort = $state(saved.sort || "smart");
  compact = $state(!!saved.compact);
  q = $state("");
  /** Task in the details pane, and the keyboard cursor. */
  selected = $state<number | null>(null);
  cursor = $state<number | null>(null);
  weekStart = $state(startOfWeek(new Date()));
  completing = $state<number[]>([]);
  dragging = $state<number | null>(null);
  menu = $state<{ top: number; left: number; items: MenuItem[] } | null>(null);
  switched = $state(0);
  toast = $state("");
  /** Bumped each minute so due times are judged again. */
  clock = $state(0);

  get tasks(): Task[] { return (this.H && this.H.tasks) || []; }
}
export const tk = new Tasks();

export function persist(): void { localStorage.setItem(LS, JSON.stringify({ view: tk.view, scope: tk.scope, sort: tk.sort, compact: tk.compact })); }
export const nowS = (): number => (void tk.clock, Math.floor(Date.now() / 1000));
export function endOfToday(): number { void tk.clock; const d = new Date(); d.setHours(23, 59, 59, 999); return Math.floor(d.getTime() / 1000); }

/** Changes a task here and in dsurf. */
export function update(t: Task, patch: Record<string, unknown>): void { Object.assign(t, patch); api("task_update", { id: t.id, patch }); }

// ------------------------------------------------------------ parsing
const PRIO: Record<string, number> = { high: 3, h: 3, "3": 3, "1": 3, medium: 2, med: 2, m: 2, "2": 2, low: 1, l: 1 };
export const REPEAT_LABEL: Record<string, string> = { daily: "Every day", weekdays: "Every weekday", weekly: "Every week", monthly: "Every month" };
export const PRIO_NAME = ["", "Low", "Medium", "High"];
/** "Review the PR friday #work !high every week" → text, due, tags, priority, repeat. */
export function parseQuick(input: string): { text: string; due: number | null; tags: string[]; priority: number; repeat: string } {
  let s = " " + input + " ";
  const tags: string[] = [];
  s = s.replace(/\s#([\p{L}\p{N}_\-/]+)/gu, (_, t) => { tags.push(t.toLowerCase()); return " "; });
  let priority = 0;
  s = s.replace(/\s!(high|medium|med|low|[hml123])\b/i, (_, p) => { priority = PRIO[p.toLowerCase()] || 0; return " "; });
  s = s.replace(/\s(!!!|!!)(?=\s)/, (_, p) => { priority = p.length === 3 ? 3 : 2; return " "; });
  let repeat = "";
  s = s.replace(/\bevery\s+(day|weekday|week|month)\b|\b(daily|weekly|monthly)\b/i, (_m, a, b) => {
    const w = (a || b).toLowerCase();
    repeat = ({ day: "daily", daily: "daily", weekday: "weekdays", week: "weekly", weekly: "weekly", month: "monthly", monthly: "monthly" } as Record<string, string>)[w];
    return " ";
  });
  // Phrases dsurfWhen does not know.
  s = s.replace(/\b(this\s+)?weekend\b/i, " saturday ").replace(/\bnext\s+week\b/i, " next monday ");
  const r = dsurfWhen.parse(s.trim());
  let due = r.due;
  if (repeat && !due) { const d = new Date(); d.setHours(9, 0, 0, 0); if (d.getTime() / 1000 <= Date.now() / 1000) d.setDate(d.getDate() + 1); due = Math.floor(d.getTime() / 1000); }
  return { text: r.text.trim() || input.trim(), due, tags, priority, repeat };
}

// ------------------------------------------------------------ scopes
export function allLists(): { name: string; color: string }[] {
  const names = new Map<string, { name: string; color: string }>(((tk.H && tk.H.lists) || []).map((l: Json) => [l.name, l]));
  for (const t of tk.tasks) if (t.list && !names.has(t.list)) names.set(t.list, { name: t.list, color: "" });
  return [...names.values()];
}
export const SMART: [string, string, string, (t: Task) => boolean][] = [
  ["today", "Today", "sun", (t) => !t.done && t.due && t.due <= endOfToday()],
  ["upcoming", "Upcoming", "calendar-blank", (t) => !t.done && t.due > endOfToday()],
  ["all", "All open", "tray", (t) => !t.done],
  ["overdue", "Overdue", "warning", (t) => !t.done && t.due && t.due < nowS()],
  ["done", "Completed", "check-circle", (t) => t.done],
];
function scopeFilter(sc = tk.scope): (t: Task) => boolean {
  const s = SMART.find((x) => x[0] === sc);
  if (s) return s[3];
  if (sc === "list:") return (t) => !t.done && !t.list;
  if (sc.startsWith("list:")) { const n = sc.slice(5); return (t) => t.list === n && !t.done; }
  if (sc.startsWith("tag:")) { const g = sc.slice(4); return (t) => (t.tags || []).includes(g) && !t.done; }
  return () => true;
}
export function scopeName(): string {
  const s = SMART.find((x) => x[0] === tk.scope);
  if (s) return s[1];
  if (tk.scope === "list:") return "Inbox";
  if (tk.scope.startsWith("list:")) return tk.scope.slice(5);
  if (tk.scope.startsWith("tag:")) return "#" + tk.scope.slice(4);
  return "Tasks";
}
export function sorted(list: Task[]): Task[] {
  const by = ({
    smart: (a: Task, b: Task) => (a.due || 9e12) - (b.due || 9e12) || b.priority - a.priority || a.id - b.id,
    due: (a: Task, b: Task) => (a.due || 9e12) - (b.due || 9e12),
    priority: (a: Task, b: Task) => b.priority - a.priority || (a.due || 9e12) - (b.due || 9e12),
    manual: (a: Task, b: Task) => (a.order || a.id) - (b.order || b.id),
    created: (a: Task, b: Task) => b.created - a.created,
  } as Record<string, (a: Task, b: Task) => number>)[tk.scope === "done" ? "done" : tk.sort] || ((a: Task, b: Task) => (b.completed || 0) - (a.completed || 0));
  return [...list].sort(by);
}
export function visible(): Task[] {
  const f = scopeFilter();
  const ql = tk.q.toLowerCase();
  return sorted(tk.tasks.filter((t) => f(t) && (!ql
    || t.text.toLowerCase().includes(ql)
    || (t.notes || "").toLowerCase().includes(ql)
    || (t.tags || []).some((g: string) => g.includes(ql.replace(/^#/, "")))
    || (t.subtasks || []).some((s: Json) => s.text.toLowerCase().includes(ql)))));
}
export function listOfScope(): string { return tk.scope.startsWith("list:") && tk.scope.length > 5 ? tk.scope.slice(5) : ""; }

export function toggle(t: Task): void {
  if (!t.done && !tk.completing.includes(t.id)) {
    tk.completing.push(t.id);
    setTimeout(() => {
      tk.completing = tk.completing.filter((x) => x !== t.id);
      const next = t.repeat ? dsurfWhen.next(t.due, t.repeat) : undefined;
      if (t.repeat) t.due = next; else { t.done = true; t.completed = nowS(); }
      api("task_toggle", { id: t.id, next_due: next });
      toast(t.repeat ? `Done. Next: ${dsurfWhen.label(next!)}` : "Done");
    }, 380);
    return;
  }
  t.done = false;
  api("task_toggle", { id: t.id });
}
export function setView(v: string): void { tk.view = v; persist(); tk.switched++; }
export function popMenu(anchor: Element, items: MenuItem[]): void {
  const r = anchor.getBoundingClientRect();
  tk.menu = { top: r.bottom + 2, left: Math.min(r.left + 20, innerWidth - 220), items };
  setTimeout(() => document.addEventListener("click", () => (tk.menu = null), { once: true }), 0);
}
let toastTimer = 0;
export function toast(t: string): void {
  tk.toast = t;
  clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => (tk.toast = ""), 2200);
}
