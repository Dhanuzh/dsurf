<script lang="ts">
  // Saved tabs: sets of pages kept under a name, opened again in one go.
  import { tick } from "svelte";
  import Icon from "../lib/Icon.svelte";
  import Fav from "../lib/Fav.svelte";
  import Empty from "./Empty.svelte";
  import { api } from "../lib/bridge";
  import { host, lib, type Json } from "./state.svelte";

  let open = $state<number | null>(null);
  let naming = $state<number | null>(null);
  let name = $state("");
  const sets = $derived.by(() => {
    const q = lib.q.trim().toLowerCase();
    return (lib.L.sets || []).filter((s: Json) => !q || s.name.toLowerCase().includes(q) || s.tabs.some((t: Json) => (t.title + t.url).toLowerCase().includes(q)));
  });
  function rename(id: number) {
    if (naming !== id) return;
    naming = null;
    if (name.trim()) api("tabset_rename", { id, text: name.trim() });
    back(`[data-set="${id}"] .ren`);
  }
  // The field or row that had the keyboard is gone: go on from here.
  let root: HTMLElement;
  function back(sel: string) {
    tick().then(() => { if (document.activeElement === document.body) (root.querySelector(sel) as HTMLElement | null)?.focus(); });
  }
  function remove(i: number) {
    const next = sets[i + 1] || sets[i - 1];
    api("tabset_delete", { id: sets[i].id });
    // The list comes back without it a moment later.
    setTimeout(() => back(next ? `[data-set="${next.id}"] .txt` : "input, button"), 200);
  }
  const keys = (run: () => void) => (e: KeyboardEvent) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); run(); } };
  const day = (at: number) => new Date(at * 1000).toLocaleDateString(undefined, { month: "short", day: "numeric", year: "numeric" });
  const focus = (n: HTMLInputElement) => { n.focus(); n.select(); };
</script>

<div bind:this={root}>
<div class="lib-head"><h1>Saved tabs</h1><button class="btn primary" onclick={() => api("ask", { label: "Name for these tabs", value: "", then: "tabset_save" })}><Icon name="tray-arrow-down" cls="sm" />Save this space's tabs</button></div>
{#if !sets.length}
  <Empty icon="browsers" title={lib.q.trim() ? "Nothing found" : "No saved tabs"} text="Saving keeps the open tabs of a space or a folder under a name and closes them. One click opens them all again." />
{:else}
  <div class="list">
    {#each sets as s, at (s.id)}
      <div class="entry" data-set={s.id}>
        <span class="fav"><Icon name="browsers" cls="sm" /></span>
        {#if naming === s.id}
          <input class="input txt" aria-label="Name" bind:value={name} use:focus onblur={() => rename(s.id)} onkeydown={(e) => { if (e.key === "Enter") rename(s.id); if (e.key === "Escape") { e.stopPropagation(); naming = null; back(`[data-set="${s.id}"] .ren`); } }} />
        {:else}
          <div class="txt" role="button" tabindex="0" title="Show the pages" aria-expanded={open === s.id} onclick={() => (open = open === s.id ? null : s.id)} onkeydown={keys(() => (open = open === s.id ? null : s.id))}><div class="t">{s.name}</div><div class="u">{s.tabs.length} {s.tabs.length === 1 ? "page" : "pages"} · {day(s.at)}</div></div>
        {/if}
        <button class="btn small" aria-label="Open all tabs of {s.name}" onclick={() => api("tabset_open", { id: s.id })}>Open all</button>
        <button class="icon-btn ren" title="Rename" aria-label="Rename {s.name}" onclick={() => { name = s.name; naming = s.id; }}><Icon name="pencil-simple" cls="sm" /></button>
        <button class="icon-btn" title="Delete" aria-label="Delete {s.name}" onclick={() => remove(at)}><Icon name="trash" cls="sm" /></button>
      </div>
      {#if open === s.id}
        {#each s.tabs as t, i (i)}
          <div class="entry sub" role="link" tabindex="0" onclick={() => api("open_url", { url: t.url, new_tab: true })} onkeydown={keys(() => api("open_url", { url: t.url, new_tab: true }))}><Fav url={t.url} /><div class="txt"><div class="t">{t.title || host(t.url)}</div><div class="u">{t.url}</div></div></div>
        {/each}
      {/if}
    {/each}
  </div>
{/if}
</div>
