// eslint-disable-next-line @typescript-eslint/no-explicit-any
export type Json = any;

export const STATUS: Record<string, string> = { planning: "Planning", running: "Working", writing: "Writing up", done: "Done", failed: "Failed", stopped: "Stopped" };
export const COL: Record<string, number> = { goal: 0, helper: 380, source: 760, answer: 1120, tasks: 1720 };
export const WIDTH: Record<string, number> = { goal: 300, helper: 320, source: 280, answer: 560, tasks: 300 };
export const BUSY = ["planning", "running", "writing"];

class WorkState {
  /** {works, work, model, dcode, skills} from dsurf. */
  D = $state.raw<Json>(null);
  /** Canvas pan and zoom; user: moved by hand (no auto fit). */
  view = $state({ x: 40, y: 40, k: 1, user: false });
  /** Where each card sits on the canvas. */
  pos = $state.raw<Record<string, [number, number]>>({});
  /** Cards dragged here, until dsurf sends their new place back. */
  moved = $state<Record<string, [number, number]>>({});
  /** Helpers whose finding is open. */
  open = $state<Record<string, boolean>>({});
  goal = $state("");
  toast = $state("");
}
export const wk = new WorkState();

/** Card elements by node id, for measuring. */
export const cards = new Map<string, HTMLElement>();

export function host(url: string): string { try { return new URL(url).hostname.replace(/^www\./, ""); } catch { return ""; } }

let toastTimer = 0;
export function toast(t: string): void {
  wk.toast = t;
  clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => (wk.toast = ""), 2000);
}
