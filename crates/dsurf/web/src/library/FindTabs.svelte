<script lang="ts">
  // Words in any open tab of this profile.
  import Fav from "../lib/Fav.svelte";
  import Empty from "./Empty.svelte";
  import { api } from "../lib/bridge";
  import { host, lib, type Json } from "./state.svelte";

  let q = $state(lib.hitsFor);
  // The words picked elsewhere (the command bar), unless you are typing.
  let box: HTMLInputElement | undefined = $state();
  $effect(() => { const w = lib.hitsFor; if (document.activeElement !== box || !q) q = w; });
  let timer = 0;
  function ask() { clearTimeout(timer); timer = window.setTimeout(() => api("find_tabs", { text: q }), 250); }
  const cut = (line: string): [string, string, string] => {
    const i = line.toLowerCase().indexOf(lib.hitsFor.toLowerCase());
    return i < 0 ? [line, "", ""] : [line.slice(0, i), line.slice(i, i + lib.hitsFor.length), line.slice(i + lib.hitsFor.length)];
  };
  const hits = $derived([...lib.hits].sort((a: Json, b: Json) => b.n - a.n));
</script>

<div class="lib-head"><h1>Find in open tabs</h1></div>
<!-- svelte-ignore a11y_autofocus -->
<input class="input q" placeholder="Words in any open tab" aria-label="Words in any open tab" autofocus bind:this={box} bind:value={q} oninput={ask} onkeydown={(e) => { if (e.key === "Enter") { clearTimeout(timer); api("find_tabs", { text: q }); } }} />
{#if hits.length}
  <div class="list">
    {#each hits as h (h.id)}
      <button class="entry hit" onclick={() => api("find_tabs_go", { tab: h.id, text: lib.hitsFor })}><Fav url={h.url} /><span class="txt"><span class="t">{h.title || host(h.url)}</span>{#each h.lines as l, i (i)}{@const c = cut(l)}<span class="u">{c[0]}<mark>{c[1]}</mark>{c[2]}</span>{/each}</span><span class="n">{h.n >= 999 ? "999+" : h.n}</span></button>
    {/each}
  </div>
{:else if lib.hitsFor.length > 1}
  <Empty icon="magnifying-glass" title="Not in any open tab" text="Unloaded tabs are searched only as far as dsurf remembers their text." />
{/if}

<style>
  .q { width: 100%; margin-bottom: 14px; }
  .hit { width: 100%; border: 0; background: none; color: inherit; font: inherit; text-align: left; align-items: flex-start; }
  .txt, .t, .u { display: block; }
  .u { white-space: normal; } mark { background: #ffe066; color: #1c1a12; border-radius: 3px; }
  .n { margin-left: auto; color: var(--muted); font-size: var(--t-label); }
</style>
