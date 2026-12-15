<script lang="ts">
  // dsurf Notes, Tasks and Focus panel (docked on the right).
  import Icon from "../lib/Icon.svelte";
  import { api } from "../lib/bridge";
  import Notes from "./Notes.svelte";
  import Tasks from "./Tasks.svelte";
  import Focus from "./Focus.svelte";
  import { flushSave, hub } from "./state.svelte";

  const TABS = [["notes", "notepad", "Notes"], ["tasks", "check-square", "Tasks"], ["focus", "timer", "Focus"]];
</script>

<svelte:document onkeydown={(e) => { if (e.key === "Escape" && !hub.editing) api("dock_close"); }} />

<div class="grain"></div>
<header class="hub-head">
  <nav class="seg" id="hub-tabs">
    {#each TABS as [id, ic, label] (id)}
      <button data-pane={id} aria-pressed={!!hub.H && hub.pane === id} onclick={() => { flushSave(); hub.editing = null; hub.pane = id; }}><Icon name={ic} cls="sm" />{label}</button>
    {/each}
  </nav>
  <span class="grow"></span>
  <button class="icon-btn" id="close" title="Close (Esc)" aria-label="Close" onclick={() => { flushSave(); api("dock_close"); }}><Icon name="x" /></button>
</header>
<main id="pane" class="hub-pane">
  {#if hub.H}
    {#if hub.pane === "notes"}<Notes />{:else if hub.pane === "tasks"}<Tasks />{:else}<Focus />{/if}
  {/if}
</main>
<div id="toast" hidden={!hub.toast} role="status">{#if hub.toast}<Icon name="check-circle" cls="sm" /><span>{hub.toast}</span>{/if}</div>
