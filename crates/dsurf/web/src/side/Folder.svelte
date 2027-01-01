<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import Glyph from "./Glyph.svelte";
  import Folder from "./Folder.svelte";
  import TabRow from "./TabRow.svelte";
  import { api } from "../lib/bridge";
  import { droppedTitle, droppedUrl } from "./drops";
  import { draggedTabs, folderMenu, isShared, showMenu, unpick, type Json } from "./state.svelte";

  let { f, hit, filtered, all = [], searching = false }: { f: Json; hit: (t: Json) => boolean; filtered: boolean; all?: Json[]; searching?: boolean } = $props();
  const inner = $derived(all.filter((x) => x.parent === f.id));
  const anyHit = (x: Json): boolean => x.tabs.some(hit) || all.some((y) => y.parent === x.id && anyHit(y));
  const shared = $derived(isShared(f));
  const count = $derived(f.feed ? (f.items || []).length : f.tabs.length);
  // Opened or closed here first; the browser's state push confirms it.
  let local = $state<boolean | null>(null);
  $effect(() => { void f.collapsed; local = null; });
  const closed = $derived(local ?? f.collapsed);

  function dropped(e: DragEvent) {
    e.preventDefault();
    e.stopPropagation();
    const dt = e.dataTransfer!;
    const folder = Number(dt.getData("text/dsurf-folder"));
    if (folder) { if (folder !== f.id) api("nest_folder", { folder, parent: f.id }); return; }
    const ids = draggedTabs(dt);
    if (ids.length > 1) { api("tabs_folder", { tabs: ids, folder: f.id }); unpick(); return; }
    if (ids.length) { api("move_to_folder", { tab: ids[0], folder: f.id }); return; }
    // A link dragged from a page: it opens in this folder (a shared folder
    // keeps it as a link everyone sees).
    const url = droppedUrl(dt);
    if (url && shared) api("shared_add", { url, folder: f.id, title: droppedTitle(dt) });
    else if (url) api("drop_link", { url, folder: f.id, title: droppedTitle(dt) });
  }
  function itemMenu(e: MouseEvent, it: Json) {
    if (!shared) return;
    e.preventDefault();
    showMenu([
      ["Open", () => api("navigate", { text: it.url, new_tab: true }), "arrow-square-out"],
      ["Remove from the shared folder", () => api("shared_remove", { folder: f.id, url: it.url }), "trash", { danger: true }],
    ], e.clientX, e.clientY);
  }
</script>

<div class="folder" class:open={!closed} class:filtered role="button" tabindex="-1" data-key={"f" + f.id} draggable="true"
  ondragstart={(e) => { e.dataTransfer!.setData("text/dsurf-folder", String(f.id)); e.dataTransfer!.effectAllowed = "move"; }}
  title={f.feed ? (shared ? "Shared folder: " + decodeURIComponent(f.feed.replace(/^file:\/+/, "")) : f.feed) : undefined}
  onclick={() => { local = !closed; api("toggle_folder", { folder: f.id }); }} onkeydown={() => {}}
  oncontextmenu={(e) => { e.preventDefault(); folderMenu(f, e.clientX, e.clientY); }}
  ondragover={(e) => e.preventDefault()} ondrop={dropped}
><span class="chev"><Icon name="caret-right" cls="xs" /></span><span class="fic">{#if f.icon}<Glyph v={f.icon} cls="sm" />{:else}<Icon name={shared ? "share-network" : f.feed ? "rss" : f.collapsed ? "folder-simple" : "folder-open"} cls="sm" />{/if}</span><span>{f.name}</span><span class="grow"></span><span class="muted">{count}</span></div>
<div class="folder-box" class:closed class:filtered data-key={"fb" + f.id}>
  <div class="folder-tabs">
    {#if !f.collapsed}
      {#each inner as x (x.id)}<div class="nested"><Folder f={x} {hit} {all} {searching} filtered={searching && !anyHit(x)} /></div>{/each}
      {#each f.tabs as t (t.id)}<TabRow tab={t} section="folder" filtered={!hit(t)} />{/each}
      {#each f.items || [] as it, i (i)}
        <div class="tab feed-item" role="button" tabindex="-1" title={it.url} onclick={() => api("navigate", { text: it.url, new_tab: true })} onkeydown={() => {}} oncontextmenu={(e) => itemMenu(e, it)}>
          <span class="fav"><Icon name={shared ? "link-simple" : "rss"} cls="xs" /></span><span class="title">{it.title}</span>
        </div>
      {/each}
      {#if f.feed && !(f.items || []).length}<div class="muted">{shared ? "Empty: drop links here" : "Loading feed…"}</div>{/if}
    {/if}
  </div>
</div>
