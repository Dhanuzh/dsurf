<script lang="ts">
  // Your own tiles first (pinned with "+"), then the sites you visit most;
  // right-click renames or removes one. Kept in this browser's storage.
  import Favicon from "./Favicon.svelte";
  import Icon from "../lib/Icon.svelte";
  import { api } from "../lib/bridge";
  import { host } from "../lib/util";
  import { readTilesNow, saveTiles, st } from "./state.svelte";

  type Tile = { url: string; title: string; own?: boolean };
  const list = $derived.by(() => {
    const t = st.tiles;
    const seen = new Set(t.pinned.map((p) => host(p.url)));
    const auto = (st.D.top || []).filter((s: { url: string }) => !t.hidden.includes(host(s.url)) && !seen.has(host(s.url)));
    return [...t.pinned.map((p) => ({ ...p, own: true })), ...auto.map((s: { url: string }) => ({ url: s.url, title: host(s.url) }))].slice(0, 10) as Tile[];
  });
  let menu = $state.raw<{ tile: Tile; x: number; y: number } | null>(null);

  function add() {
    const url = prompt("Address of the site", "https://");
    if (!url || !/^https?:\/\/\S+\.\S+/i.test(url.trim())) return;
    const name = prompt("Name on the tile", host(url.trim())) || host(url.trim());
    const s = readTilesNow();
    s.pinned = [...s.pinned.filter((p) => p.url !== url.trim()), { url: url.trim(), title: name.trim().slice(0, 30) }];
    s.hidden = s.hidden.filter((h) => h !== host(url.trim()));
    saveTiles(s);
  }
  function rename(s: Tile) {
    const name = prompt("Name on the tile", s.title || host(s.url));
    if (!name) return;
    const t = readTilesNow();
    t.pinned = [...t.pinned.filter((p) => p.url !== s.url), { url: s.url, title: name.trim().slice(0, 30) }];
    saveTiles(t);
  }
  function remove(s: Tile) {
    const t = readTilesNow();
    t.pinned = t.pinned.filter((p) => p.url !== s.url);
    if (!s.own || (st.D.top || []).some((x: { url: string }) => host(x.url) === host(s.url))) t.hidden = [...new Set([...t.hidden, host(s.url)])];
    saveTiles(t);
  }
  function openMenu(e: MouseEvent, tile: Tile) {
    e.preventDefault();
    menu = { tile, x: e.clientX, y: e.clientY };
    setTimeout(() => addEventListener("click", () => (menu = null), { once: true }), 0);
  }
</script>

<div class="tiles" id="tiles" hidden={!st.layout.tiles}>
  {#each list as s (s.url)}
    <button class="tile" title={s.url} onclick={() => api("start_go", { text: s.url })} oncontextmenu={(e) => openMenu(e, s)}>
      <Favicon url={s.url} /><span class="tn">{s.title || host(s.url)}</span>
    </button>
  {/each}
  <button class="tile add" title="Add a site to the Start page" onclick={add}>
    <span class="fav"><Icon name="plus" cls="sm" /></span><span class="tn">Add</span>
  </button>
</div>
{#if menu}
  {@const m = menu}
  <div class="tile-menu" style:left="{m.x}px" style:top="{m.y}px">
    <button onclick={() => { menu = null; rename(m.tile); }}>Rename</button>
    <button onclick={() => { menu = null; remove(m.tile); }}>Remove</button>
  </div>
{/if}
