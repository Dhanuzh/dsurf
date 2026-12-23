import { ask } from "../lib/bridge";

// eslint-disable-next-line @typescript-eslint/no-explicit-any
export type Json = any;
export type Editing = { name: string; old: string; text: string; preview: boolean; dirty: boolean; key: string };

class Hub {
  /** Notes, tasks, focus and time data from dsurf. */
  H = $state.raw<Json>(null);
  pane = $state("notes");
  /** The note being written (null: the list). */
  editing = $state<Editing | null>(null);
  /** Why the note could not be saved ("" = it could). */
  unsaved = $state("");
  toast = $state("");
}
export const hub = new Hub();

let saveTimer = 0, keys = 0;
export function queueSave(): void { if (hub.editing) hub.editing.dirty = true; clearTimeout(saveTimer); saveTimer = window.setTimeout(flushSave, 700); }
export function flushSave(): void {
  clearTimeout(saveTimer);
  const e = hub.editing;
  if (!e || !e.dirty || (!e.text.trim() && !e.old)) return;
  const note = { name: e.name || "", old: e.old || "", text: e.text, key: e.key };
  ask("note_save", note).then((ok) => { if (!ok) saveFailed("dsurf did not answer", note); });
  e.dirty = false;
}
/** dsurf could not write a note: it stays (or comes back) on screen. */
export function saveFailed(why: string, sent: Json): void {
  if (hub.editing?.key !== sent.key) hub.editing = { name: sent.name || "", old: sent.old || "", text: sent.text || "", preview: false, dirty: true, key: sent.key };
  hub.pane = "notes";
  hub.editing!.dirty = true;
  hub.unsaved = why;
  clearTimeout(saveTimer);
  saveTimer = window.setTimeout(flushSave, 10_000);
}
export function openEditor(n: { name: string; text: string }): void {
  flushSave();
  if (hub.unsaved) return;
  hub.editing = { name: n.name, old: n.name, text: n.text, preview: false, dirty: false, key: `h${++keys}-${Math.random().toString(36).slice(2, 8)}` };
  setTimeout(() => (document.getElementById("note-text") as HTMLElement | null)?.focus(), 30);
}
export function dur(s: number): string {
  if (s < 60) return `${s}s`;
  const m = Math.round(s / 60);
  return m < 60 ? `${m} min` : `${Math.floor(m / 60)} h ${m % 60} min`;
}
