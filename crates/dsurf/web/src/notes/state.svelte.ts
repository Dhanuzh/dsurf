import { api, ask } from "../lib/bridge";
import { loadJson } from "../lib/util";

// eslint-disable-next-line @typescript-eslint/no-explicit-any
export type Json = any;
export type Ed = { name: string; old: string; folder: string; title: string; text: string; dirty: boolean; key: string };
export type MenuItem = [string, () => void];

const LS = "dsurf.notes.view";
const saved = (loadJson(LS) || {}) as { scope?: string; mode?: string };

class Notes {
  /** The notes list and folders (dsurf.hub). */
  H = $state.raw<Json>(null);
  /** all|fav|recent|tasks|folder:<f>|tag:<t> */
  scope = $state(saved.scope || "all");
  /** write|split|preview */
  mode = $state(saved.mode || "write");
  q = $state("");
  /** The note being edited. */
  ed = $state<Ed | null>(null);
  /** Why the note could not be saved ("" = it could). */
  unsaved = $state("");
  dragging = $state<string | null>(null);
  menu = $state<{ top: number; left: number; items: MenuItem[] } | null>(null);
  /** Version history of a note, and the version being looked at. */
  hist = $state.raw<{ name: string; list: Json[] } | null>(null);
  version = $state.raw<{ name: string; text: string; at?: number } | null>(null);
  toast = $state("");

  get notes(): Json[] { return (this.H && this.H.notes) || []; }
}
export const nt = new Notes();

export function persist(): void { localStorage.setItem(LS, JSON.stringify({ scope: nt.scope, mode: nt.mode })); }

// ------------------------------------------------------------ front matter
export function splitFront(text: string): { front: string | null; body: string } {
  const m = /^---\r?\n([\s\S]*?)\r?\n---\r?\n?/.exec(text);
  return m ? { front: m[1], body: text.slice(m[0].length) } : { front: null, body: text };
}
export function tagsOf(text: string): string[] {
  const out: string[] = [];
  const add = (t: string) => { t = t.trim().replace(/^["'#]+|["']+$/g, "").toLowerCase().replace(/[^\p{L}\p{N}_\-/]/gu, ""); if (t && !/^\d+$/.test(t) && !out.includes(t)) out.push(t); };
  const { front, body } = splitFront(text);
  if (front) { const m = /^tags:\s*(.*)$/m.exec(front); if (m) m[1].replace(/^\[|\]$/g, "").split(",").forEach(add); }
  let code = false;
  for (const l of body.split("\n")) {
    if (/^\s*```/.test(l)) { code = !code; continue; }
    if (code) continue;
    for (const m of l.matchAll(/(?:^|\s)#([\p{L}\p{N}_\-/]+)/gu)) add(m[1]);
  }
  return out;
}
/** Tags added from the editor go into front matter, so the text stays clean. */
export function setFrontTags(text: string, tags: string[]): string {
  const { front, body } = splitFront(text);
  const line = tags.length ? `tags: [${tags.join(", ")}]` : "";
  let f = front === null ? "" : front.split(/\r?\n/).filter((l) => !/^tags:/.test(l)).join("\n");
  f = [line, f].filter(Boolean).join("\n");
  return f ? `---\n${f}\n---\n${body}` : body;
}
export function frontTags(text: string): string[] {
  const { front } = splitFront(text);
  const m = front && /^tags:\s*(.*)$/m.exec(front);
  return m ? m[1].replace(/^\[|\]$/g, "").split(",").map((t) => t.trim().replace(/^#/, "").toLowerCase()).filter(Boolean) : [];
}

export function inScope(n: Json, sc = nt.scope): boolean {
  if (sc === "all") return true;
  if (sc === "fav") return n.favorite;
  if (sc === "recent") return n.modified > Date.now() / 1000 - 7 * 86400;
  if (sc === "tasks") return n.open_tasks > 0;
  if (sc.startsWith("folder:")) { const f = sc.slice(7); return n.folder === f || n.folder.startsWith(f + "/"); }
  if (sc.startsWith("tag:")) return (n.tags || []).includes(sc.slice(4));
  return true;
}
export function setScope(s: string): void { nt.scope = s; persist(); }

// ------------------------------------------------------------ saving
let saveTimer = 0;
// Each opened note has a key: dsurf's answer to a save names it, so an
// answer for the last note never lands on the one opened since.
let keys = 0;
export const newKey = (): string => `n${++keys}-${Math.random().toString(36).slice(2, 8)}`;

// A note that could not be saved is also kept here, so it survives closing
// the page or dsurf; it comes back when Notes opens again.
const DRAFT = "dsurf.notes.unsaved";
export function takeDraft(): Ed | null { return loadJson<Ed>(DRAFT); }
function dropDraft(): void { localStorage.removeItem(DRAFT); }

/** dsurf could not write a note: keep its text on screen, and try again. */
export function saveFailed(key: string, why: string, sent: Json): void {
  if (nt.ed?.key !== key) {
    // Another note was opened meanwhile: the unsaved one comes back.
    const ed: Ed = { name: sent.old || "", old: sent.old || "", folder: sent.folder || "", title: sent.name || "", text: sent.text || "", dirty: true, key };
    if (nt.ed && nt.ed.dirty && nt.ed.text.trim()) { localStorage.setItem(DRAFT, JSON.stringify(ed)); return; }
    nt.ed = ed;
  }
  nt.ed!.dirty = true;
  nt.unsaved = why || "unknown reason";
  try { localStorage.setItem(DRAFT, JSON.stringify(nt.ed)); } catch { /* no room: the text stays on screen */ }
  clearTimeout(saveTimer);
  saveTimer = window.setTimeout(() => flush({ force: true }), 10_000);
}
export function saveDone(): void {
  if (nt.unsaved) { nt.unsaved = ""; dropDraft(); toast("Saved"); }
}
export function discard(): void { clearTimeout(saveTimer); nt.unsaved = ""; dropDraft(); nt.ed = null; }
/** True when the open note must stay: it is not saved yet. */
export function mustStay(): boolean {
  if (!nt.unsaved) return false;
  toast("This note is not saved yet: try again, or discard it");
  flush({ force: true });
  return true;
}
export function queue(): void {
  if (!nt.ed) return;
  nt.ed.dirty = true;
  clearTimeout(saveTimer);
  saveTimer = window.setTimeout(() => flush(), 700);
}
export function flush(extra: { force?: boolean; snapshot?: boolean } = {}): void {
  clearTimeout(saveTimer);
  const ed = nt.ed;
  if (!ed || (!ed.dirty && !extra.force)) return;
  if (!ed.text.trim() && !ed.title.trim() && !ed.old) return;
  const note = { name: ed.title.trim() || "", folder: ed.folder, old: ed.old || "", text: ed.text, key: ed.key };
  ask("note_save", { ...note, snapshot: !!extra.snapshot }).then((ok) => { if (!ok) saveFailed(note.key, "dsurf did not answer", note); });
  ed.dirty = false;
}
export function openNote(name: string): void {
  if (nt.ed && nt.ed.old === name) return;
  if (mustStay()) return;
  flush();
  api("note_read", { name });
}
export function openNew(folder?: string): void {
  if (mustStay()) return;
  flush();
  const f = folder !== undefined ? folder : nt.scope.startsWith("folder:") ? nt.scope.slice(7) : "";
  const tag = nt.scope.startsWith("tag:") ? nt.scope.slice(4) : "";
  nt.ed = { name: "", old: "", folder: f, title: "", text: tag ? `---\ntags: [${tag}]\n---\n` : "", dirty: false, key: newKey() };
  setTimeout(() => (document.getElementById("nt-title") as HTMLElement | null)?.focus(), 30);
}
export function popMenu(anchor: Element, items: MenuItem[]): void {
  const r = anchor.getBoundingClientRect();
  nt.menu = { top: r.bottom + 2, left: Math.min(r.left + 20, innerWidth - 220), items };
  setTimeout(() => document.addEventListener("click", () => (nt.menu = null), { once: true }), 0);
}
let toastTimer = 0;
export function toast(t: string): void {
  nt.toast = t;
  clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => (nt.toast = ""), 2400);
}
