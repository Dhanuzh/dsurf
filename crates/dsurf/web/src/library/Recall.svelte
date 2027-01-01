<script lang="ts">
  // Everything of yours in one search: history, bookmarks, tabs, notes, tasks.
  import Fav from "../lib/Fav.svelte";
  import Icon from "../lib/Icon.svelte";
  import Empty from "./Empty.svelte";
  import { api } from "../lib/bridge";
  import { host, lib, type Json } from "./state.svelte";

  let q = $state(lib.found?.q || "");
  let box: HTMLInputElement | undefined = $state();
  $effect(() => { const f = lib.found; if (f?.open) q = f.q; });
  let timer = 0;
  const now = () => { clearTimeout(timer); api("recall_find", { text: q }); };
  function later() { clearTimeout(timer); timer = window.setTimeout(now, 250); }
  const KIND: Record<string, [string, string]> = { tab: ["browsers", "Open tab"], note: ["notepad", "Note"], task: ["check-circle", "Task"], bookmark: ["bookmarks-simple", "Bookmark"], history: ["clock-counter-clockwise", "Visited"] };
  const hits = $derived((lib.found?.hits || []) as Json[]);
  function open(h: Json) {
    if (h.kind === "note") api("open_notes", { name: h.to });
    else if (h.kind === "task") api("open_tasks");
    else api("navigate", { text: h.to, new_tab: true });
  }
</script>

<div class="lib-head"><h1>Find anything of yours</h1></div>
<div class="row">
  <!-- svelte-ignore a11y_autofocus -->
  <input class="input q" placeholder="What was it about?" aria-label="Search everything of yours" autofocus bind:this={box} bind:value={q} oninput={later} onkeydown={(e) => { if (e.key === "Enter") now(); }} />
  {#if !lib.aiOff}<button class="btn" id="recall-ask" disabled={!hits.length} title="The agent answers from these, with the source of each statement" onclick={() => api("recall_ask", { text: q })}><Icon name="sparkle" cls="sm" />Ask with sources</button>{/if}
</div>
{#if hits.length}
  <div class="list">
    {#each hits as h, i (i)}
      <button class="entry hit" onclick={() => open(h)}>{#if h.to.startsWith("http")}<Fav url={h.to} />{:else}<Icon name={KIND[h.kind][0]} cls="sm" />{/if}
        <span class="txt"><span class="t">{h.name || host(h.to)}</span>{#if h.text}<span class="u">{h.text}</span>{/if}</span><span class="n">{KIND[h.kind][1]}</span></button>
    {/each}
  </div>
{:else if lib.found && lib.found.q}
  <Empty icon="magnifying-glass" title="Nothing found" text="Try other words for it. Pages in private windows are never kept." />
{:else}
  <Empty icon="magnifying-glass" title="History, bookmarks, tabs, notes and tasks" text="Words match in other forms and with related words: “cost” finds “pricing”. Nothing leaves this computer until you press Ask." />
{/if}

<style>
  .row { display: flex; gap: 8px; margin-bottom: 14px; } .q { flex: 1; }
  .hit { width: 100%; border: 0; background: none; color: inherit; font: inherit; text-align: left; align-items: flex-start; }
  .txt, .t, .u { display: block; } .u { white-space: normal; }
  .n { margin-left: auto; color: var(--muted); font-size: var(--t-label); white-space: nowrap; }
</style>
