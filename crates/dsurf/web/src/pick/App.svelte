<script lang="ts">
  // dsurf split picker: the empty side of a new split view lists the open
  // tabs; a click (or Enter) puts one there, or what is typed opens there.
  import { onMount } from "svelte";
  import { api } from "../lib/bridge";
  import { host } from "../lib/util";
  import { pick } from "./state.svelte";

  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  type Tab = any;
  let query = $state("");
  let sel = $state(0);
  let broken = $state<Record<string, boolean>>({});
  let input: HTMLInputElement;

  const tabs = $derived.by(() => {
    const S = pick.S;
    if (!S) return [] as Tab[];
    const out: Tab[] = [...(S.essentials || [])];
    for (const w of S.workspaces || []) {
      if (w.id !== S.current) continue;
      out.push(...(w.pinned || []), ...(w.tabs || []));
      for (const f of w.folders || []) out.push(...(f.tabs || []));
    }
    return out.filter((t) => t && t.url && !t.url.startsWith(location.origin) && !(S.split || []).includes(t.id));
  });
  const shown = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return tabs.filter((t) => !q || `${t.title || ""} ${t.url}`.toLowerCase().includes(q));
  });
  $effect(() => { if (sel >= shown.length) sel = 0; });

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      if (shown.length) sel = (sel + (e.key === "ArrowDown" ? 1 : shown.length - 1)) % shown.length;
    } else if (e.key === "Enter") {
      e.preventDefault();
      // A matching tab wins; otherwise what was typed opens on this side.
      const q = query.trim();
      if (shown[sel]) api("pick_tab", { tab: shown[sel].id });
      else if (q) api("pick_url", { text: q });
    } else if (e.key === "Escape") {
      api("unsplit");
    }
  }
  onMount(() => { setTimeout(() => input.focus(), 50); });
</script>

<div class="grain"></div>
<div class="pick">
  <h1>Pick a tab for this side</h1>
  <p>Or type an address or a search and press Enter.</p>
  <input id="q" class="input" placeholder="Filter tabs, or enter an address" spellcheck="false" aria-label="Filter tabs or enter an address"
    bind:this={input} bind:value={query} oninput={() => (sel = 0)} {onkeydown} />
  <div id="tabs" role="listbox" aria-label="Open tabs">
    {#each shown as t, i (t.id)}
      <button class="pt" class:sel={i === sel} role="option" aria-selected={i === sel} onclick={() => api("pick_tab", { tab: t.id })}>
        {#if t.favicon && !broken[t.id]}<img src={t.favicon} alt="" onerror={() => (broken[t.id] = true)} />{:else}<span class="ph">{(host(t.url) || "?")[0].toUpperCase()}</span>{/if}<span class="t">{t.title || t.url}</span><span class="h">{host(t.url)}</span>
      </button>
    {/each}
    {#if !shown.length}<p>{query.trim() ? "No open tab matches: press Enter to open it here." : "No other tabs open: type an address or a search."}</p>{/if}
  </div>
</div>
