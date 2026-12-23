<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import Fav from "../lib/Fav.svelte";
  import Empty from "./Empty.svelte";
  import { api } from "../lib/bridge";
  import { countLinks, host, lib, type Json } from "./state.svelte";

  let open = $state<number[]>([]);
  const roots = $derived<Json[]>(lib.L.bookmarks || []);
  // While searching: the matching bookmarks, flat.
  const nodes = $derived.by(() => {
    if (!lib.q) return roots;
    const ql = lib.q.toLowerCase();
    const walk = (ns: Json[]): Json[] => ns.flatMap((n) => n.url
      ? ((n.title || "").toLowerCase().includes(ql) || n.url.toLowerCase().includes(ql) ? [n] : [])
      : walk(n.children || []));
    return walk(roots);
  });
</script>

{#snippet tree(list: Json[], depth: number)}
  {#each list as n (n.id)}
    {#if n.url}
      <div class="entry" style:padding-left="{12 + depth * 18}px" title={n.url} role="link" tabindex="-1" onclick={() => api("open_url", { url: n.url, new_tab: true })} onkeydown={() => {}}>
        <Fav url={n.url} /><div class="txt"><div class="t">{n.title || host(n.url)}</div><div class="u">{n.url}</div></div>
        <button class="icon-btn x" title="Delete bookmark" onclick={(e) => { e.stopPropagation(); api("bookmark_remove", { id: n.id }); }}><Icon name="trash" cls="sm" /></button>
      </div>
    {:else}
      {@const isOpen = open.includes(n.id)}
      <div class="entry folder-row" class:open={isOpen} style:padding-left="{12 + depth * 18}px" role="button" tabindex="-1"
        onclick={() => (open = isOpen ? open.filter((x) => x !== n.id) : [...open, n.id])} onkeydown={() => {}}>
        <span class="chev"><Icon name="caret-right" cls="xs" /></span><span class="fav fold"><Icon name={isOpen ? "folder-open" : "folder-simple"} cls="sm" /></span>
        <div class="txt t">{n.title}</div><span class="when">{countLinks(n.children)}</span>
        <button class="icon-btn x" title="Delete folder and its bookmarks" onclick={(e) => { e.stopPropagation(); api("bookmark_remove", { id: n.id }); }}><Icon name="trash" cls="sm" /></button>
      </div>
      {#if isOpen}{@render tree(n.children || [], depth + 1)}{/if}
    {/if}
  {/each}
{/snippet}

<div class="lib-head">
  <h1>Bookmarks</h1>
  <input aria-label="Search bookmarks" class="input" type="search" placeholder="Search bookmarks" style:width="240px" bind:value={lib.q} />
</div>
{#if !roots.length}
  <Empty icon="star" title="No bookmarks yet" text="Press Ctrl+D or the star in the address bar, or bring them over from another browser."
    action={["Import from another browser", () => api("open_settings", { pane: "import" }), "tray-arrow-down"]} />
{:else}
  {#if lib.q && !nodes.length}<div class="empty">No bookmarks match.</div>{/if}
  {#if nodes.length}<div class="list">{@render tree(nodes, 0)}</div>{/if}
{/if}
