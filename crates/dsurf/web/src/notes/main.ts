// dsurf Notes (Svelte). dsurf sends the list through window.dsurf.hub(data)
// and one note through dsurf.note(n).
import { mount } from "svelte";
import App from "./App.svelte";
import { flush, mustStay, newKey, nt, queue, saveDone, saveFailed, takeDraft, toast, type Json } from "./state.svelte";
import { api } from "../lib/bridge";

window.dsurf = {
  update(state: unknown) { dsurfTheme.apply(state); },
  hub(data: Json) {
    nt.H = data;
    const ed = nt.ed;
    if (ed && ed.old && !nt.notes.some((n) => n.name === ed.old) && !ed.dirty) nt.ed = null; // deleted elsewhere
  },
  note(n: Json) {
    if (mustStay()) return;
    flush();
    nt.ed = { name: n.name || "", old: n.name || "", folder: n.folder || "", title: n.title !== undefined ? n.title : "", text: n.text || "", dirty: false, key: newKey() };
    if (!n.name) { // a new note from a page: not saved yet
      nt.ed.folder = nt.scope.startsWith("folder:") ? nt.scope.slice(7) : "";
      queue();
    }
    setTimeout(() => {
      const t = document.getElementById("nt-text") as HTMLTextAreaElement | null;
      if (t && !n.name) { t.focus(); t.setSelectionRange(t.value.length, t.value.length); }
    }, 30);
  },
  noteSaved(name: string, key?: string) {
    const ed = nt.ed;
    // Another note's (or another page's) save.
    if (!ed || ed.key !== key) return;
    saveDone();
    ed.old = name;
    if (!ed.title.trim()) ed.title = name.slice(name.lastIndexOf("/") + 1);
  },
  noteFailed(d: Json) { if (/^n/.test(d.note?.key || "")) saveFailed(d.note.key, d.why, d.note); },
  noteMoved(from: string, to: string) {
    const ed = nt.ed;
    if (ed && ed.old === from) { ed.old = to; const i = to.lastIndexOf("/"); ed.folder = i < 0 ? "" : to.slice(0, i); }
  },
  noteHistory(data: { name: string; list: Json[] }) { nt.version = null; nt.hist = data; },
  noteVersion(v: { name: string; text: string }) { if (nt.hist) nt.version = v; },
  toast,
};
mount(App, { target: document.body });
const draft = takeDraft();
if (draft) {
  nt.ed = { ...draft, key: newKey(), dirty: true };
  nt.unsaved = "kept from last time";
  flush();
}
api("notes_ready");
