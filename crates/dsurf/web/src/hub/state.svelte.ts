import { api } from "../lib/bridge";

// eslint-disable-next-line @typescript-eslint/no-explicit-any
export type Json = any;
export type Editing = { name: string; old: string; text: string; preview: boolean };

class Hub {
  /** Notes, tasks, focus and time data from dsurf. */
  H = $state.raw<Json>(null);
  pane = $state("notes");
  /** The note being written (null: the list). */
  editing = $state<Editing | null>(null);
  toast = $state("");
}
export const hub = new Hub();

let saveTimer = 0;
export function queueSave(): void { clearTimeout(saveTimer); saveTimer = window.setTimeout(flushSave, 700); }
export function flushSave(): void {
  clearTimeout(saveTimer);
  const e = hub.editing;
  if (!e || (!e.text.trim() && !e.old)) return;
  api("note_save", { name: e.name || "", old: e.old || "", text: e.text });
}
export function openEditor(n: { name: string; text: string }): void {
  hub.editing = { name: n.name, old: n.name, text: n.text, preview: false };
  setTimeout(() => (document.getElementById("note-text") as HTMLElement | null)?.focus(), 30);
}
export function dur(s: number): string {
  if (s < 60) return `${s}s`;
  const m = Math.round(s / 60);
  return m < 60 ? `${m} min` : `${Math.floor(m / 60)} h ${m % 60} min`;
}
