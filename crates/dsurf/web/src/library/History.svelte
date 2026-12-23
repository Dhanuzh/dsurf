<script lang="ts">
  import { onMount } from "svelte";
  import Icon from "../lib/Icon.svelte";
  import Fav from "../lib/Fav.svelte";
  import Empty from "./Empty.svelte";
  import { api } from "../lib/bridge";
  import { host, lib, type Json } from "./state.svelte";

  let search: HTMLInputElement;
  let text = $state(lib.q);
  let t = 0;
  let menu = $state<{ top: number; left: number } | null>(null);
  onMount(() => { setTimeout(() => { if (document.activeElement === document.body) search.focus(); }, 0); });

  function dayLabel(secs: number, now: number) {
    const d = new Date(secs * 1000), tt = new Date(now * 1000);
    const start = new Date(tt.getFullYear(), tt.getMonth(), tt.getDate()).getTime() / 1000;
    if (secs >= start) return "Today";
    if (secs >= start - 86400) return "Yesterday";
    if (secs >= start - 6 * 86400) return d.toLocaleDateString(undefined, { weekday: "long" });
    return d.toLocaleDateString(undefined, { year: "numeric", month: "long", day: "numeric" });
  }
  // Pages grouped by day (one "Matches" group while searching).
  const days = $derived.by(() => {
    const L = lib.L;
    const sorted: Json[] = lib.q ? L.history : [...L.history].sort((a: Json, b: Json) => b.last - a.last);
    const out: { day: string; items: Json[] }[] = [];
    for (const v of sorted) {
      const day = lib.q ? "Matches" : dayLabel(v.last, L.now);
      if (!out.length || out[out.length - 1].day !== day) out.push({ day, items: [] });
      out[out.length - 1].items.push(v);
    }
    return out;
  });
  function toggleMenu(e: MouseEvent) {
    if (menu) { menu = null; return; }
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    menu = { top: r.bottom + 4, left: Math.min(r.left, innerWidth - 190) };
  }
  let pop: HTMLDivElement | undefined = $state();
</script>

<svelte:document onmousedown={(e) => { const tg = e.target as Element; if (menu && pop && !pop.contains(tg) && !(tg.textContent || "").startsWith("Clear")) menu = null; }} />

<div class="lib-head">
  <h1>History</h1>
  <input aria-label="Search history" class="input" type="search" placeholder="Search history" style:width="240px" bind:this={search} bind:value={text}
    oninput={() => { clearTimeout(t); t = window.setTimeout(() => { lib.q = text; api("library_query", { text: lib.q }); }, 160); }} />
  <button class="btn" onclick={toggleMenu}><Icon name="broom" cls="sm" />Clear…</button>
</div>
{#if !lib.L.history.length}
  {#if lib.q}<Empty icon="magnifying-glass" title="No pages match" text="Nothing in your history matches “{lib.q}”." />
  {:else}<Empty icon="clock-counter-clockwise" title="No history yet" text="Pages you visit in this profile show up here, grouped by day." action={["Import from another browser", () => api("open_settings", { pane: "import" }), "tray-arrow-down"]} />{/if}
{/if}
{#each days as g, gi (gi + g.day)}
  <div class="day">{g.day}</div>
  <div class="list">
    {#each g.items as v (v.url)}
      <div class="entry" title={v.url} role="link" tabindex="-1" onclick={() => api("open_url", { url: v.url, new_tab: true })} onkeydown={() => {}}>
        <Fav url={v.url} /><div class="txt"><div class="t">{v.title || host(v.url)}</div><div class="u">{v.url}</div></div>
        <span class="when">{new Date(v.last * 1000).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" })}</span>
        <button class="icon-btn x" title="Forget this page" onclick={(e) => { e.stopPropagation(); api("history_delete", { url: v.url }); }}><Icon name="x" cls="sm" /></button>
      </div>
    {/each}
  </div>
{/each}
{#if menu}
  <div class="menu-pop" style:top="{menu.top}px" style:left="{menu.left}px" bind:this={pop}>
    {#each [[1, "Last hour"], [12, "Last 12 hours"], [24, "Today"], [168, "Last week"], [720, "Last month"], [0, "Everything"]] as [h, label] (h)}
      <button onclick={() => { menu = null; api("history_clear_range", { hours: h }); }}>{label}</button>
    {/each}
  </div>
{/if}
