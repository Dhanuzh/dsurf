<script lang="ts">
  // The space's tabs: pinned tabs and folders, then the open tabs.
  import Icon from "../lib/Icon.svelte";
  import TabRow from "./TabRow.svelte";
  import Folder from "./Folder.svelte";
  import { api } from "../lib/bridge";
  import { curSpace, label, sd, type Json } from "./state.svelte";

  let { lists = $bindable() }: { lists?: HTMLDivElement } = $props();
  const S = $derived(sd.S);
  const ws = $derived(curSpace(S));
  const q = $derived(sd.tabFilter.trim().toLowerCase());
  const hit = $derived((t: Json) => !q || `${label(t)} ${t.url}`.toLowerCase().includes(q));
  // While searching, a folder with a match shows open.
  const has = (f: Json): boolean => f.tabs.some(hit) || (ws.folders || []).some((x: Json) => x.parent === f.id && has(x));
  const folders = $derived((ws.folders || []).map((f: Json) => (q && has(f) ? { ...f, collapsed: false } : f)));
  const roots = $derived(folders.filter((f: Json) => !folders.some((p: Json) => p.id === f.parent)));
  const ntb = $derived((S.prefs || {}).new_tab_button || "list");
  const shown = $derived(!q ? 1 : [...ws.pinned, ...(ws.folders || []).flatMap((f: Json) => f.tabs), ...ws.tabs].filter(hit).length);
</script>

<div id="lists" class:filtering={!!q} bind:this={lists}>
  <div id="pinned">
    {#each ws.pinned as t (t.id)}<TabRow tab={t} section="pinned" filtered={!hit(t)} />{/each}
    {#each roots as f (f.id)}<Folder {f} {hit} all={folders} searching={!!q} filtered={!!q && !has(f)} />{/each}
  </div>
  <div id="sep"></div>
  <button id="new-tab" class="row new-tab-row" hidden={ntb !== "top"} onclick={() => api("new_tab")}><Icon name="plus" cls="sm" /><span>New tab</span></button>
  <div id="tabs">
    {#each ws.tabs as t (t.id)}<TabRow tab={t} section="tabs" filtered={!hit(t)} />{/each}
    {#if ntb === "list"}<button class="row new-tab-row" onclick={() => api("new_tab")}><Icon name="plus" cls="sm" /><span>New tab</span></button>{/if}
  </div>
  {#if q && !shown}<div class="muted" id="tab-filter-none">No matching tabs</div>{/if}
</div>
