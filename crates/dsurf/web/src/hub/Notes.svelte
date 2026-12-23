<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import Markdown from "../lib/Markdown.svelte";
  import { api } from "../lib/bridge";
  import { flushSave, hub, openEditor, queueSave } from "./state.svelte";

  function ago(secs: number) {
    const d = new Date(secs * 1000), now = new Date();
    return d.toDateString() === now.toDateString()
      ? d.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" })
      : d.toLocaleDateString(undefined, { month: "short", day: "numeric" });
  }
  const H = $derived(hub.H);
</script>

{#if hub.editing}
  {@const ed = hub.editing}
  <div class="hub-row">
    <button class="icon-btn" title="Back to all notes" aria-label="Back to all notes" onclick={() => { flushSave(); hub.editing = null; }}><Icon name="caret-left" cls="sm" /></button>
    <input class="input note-name" aria-label="Title" placeholder="Title (from the first line if empty)" bind:value={ed.name} oninput={queueSave} />
    <button class="icon-btn" class:on={ed.preview} title="Preview" aria-label="Preview" aria-pressed={!!ed.preview} onclick={() => (ed.preview = !ed.preview)}><Icon name="eye" cls="sm" /></button>
    <button class="icon-btn danger" title="Delete note" aria-label="Delete note" onclick={() => { if (ed.old) api("note_delete", { name: ed.old }); hub.unsaved = ""; hub.editing = null; }}><Icon name="trash" cls="sm" /></button>
  </div>
  {#if ed.preview}
    <Markdown text={ed.text} cls="note-preview" />
  {:else}
    <textarea class="input note-text" id="note-text" aria-label="Note text" placeholder="Write in Markdown…" spellcheck="true" bind:value={ed.text} oninput={queueSave}></textarea>
  {/if}
  {#if hub.unsaved}
    <div class="unsaved" role="alert"><Icon name="warning" cls="sm" /><span>Not saved: {hub.unsaved}. Your text is kept here.</span>
      <button class="btn small" onclick={() => { ed.dirty = true; flushSave(); }}>Try again</button>
      <button class="btn small ghost" onclick={() => { hub.unsaved = ""; hub.editing = null; }}>Discard</button></div>
  {:else}
    <div class="muted small">Saved automatically.</div>
  {/if}
{:else}
  <div class="hub-row">
    <button class="btn primary" onclick={() => openEditor({ name: "", text: "" })}><Icon name="plus" cls="sm" />New note</button>
    <button class="btn" onclick={() => api("note_from_page")}><Icon name="link-simple" cls="sm" />From this page</button>
    <span class="grow"></span>
    <button class="icon-btn" title="Open Notes (folders, tags, history)" onclick={() => api("open_notes")}><Icon name="arrow-square-out" cls="sm" /></button>
    <button class="icon-btn" title="Open the notes folder ({H.notes_dir})" onclick={() => api("notes_folder")}><Icon name="folder-open" cls="sm" /></button>
  </div>
  {#if !H.notes.length}
    <div class="hub-empty"><Icon name="notepad" cls="xl" /><div>No notes yet.</div><div class="muted">Notes are Markdown files in your Documents folder, so any editor can open them.</div></div>
  {:else}
    <div class="note-list">
      {#each H.notes as n (n.name)}
        <button class="note-item" onclick={() => api("note_read", { name: n.name })}><div class="nt"><div class="n">{n.name}</div><div class="p">{n.preview || "Empty note"}</div></div><span class="when">{ago(n.modified)}</span></button>
      {/each}
    </div>
  {/if}
{/if}
