<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import Empty from "./Empty.svelte";
  import { api } from "../lib/bridge";
  import { lib, type Json } from "./state.svelte";
  import { percent, progress } from "../lib/download";
  import { size } from "../lib/util";

  function dayTime(secs: number) {
    if (!secs) return "";
    const d = new Date(secs * 1000), now = new Date();
    return d.toDateString() === now.toDateString()
      ? d.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" })
      : d.toLocaleDateString(undefined, { month: "short", day: "numeric" });
  }
  function line(d: Json) {
    const state = d.state === "in_progress" ? progress(d, true)
      : d.state === "complete" ? size(d.total || d.received) : d.state === "canceled" ? "Canceled" : "Failed";
    let h = "";
    try { h = new URL(d.url).hostname.replace(/^www\./, ""); } catch { /* not a link */ }
    return [state, h, dayTime(d.at)].filter(Boolean).join(" · ");
  }
  const refresh = (ms: number) => setTimeout(() => api("library_query", { text: lib.q }), ms);
  const items = $derived.by(() => {
    const ql = lib.q.trim().toLowerCase();
    return lib.L.downloads.filter((d: Json) => !ql || (d.name || "").toLowerCase().includes(ql) || (d.url || "").toLowerCase().includes(ql));
  });
</script>

<div class="lib-head"><h1>Downloads</h1><button class="btn" onclick={() => { api("downloads_clear"); refresh(120); }}>Clear list</button></div>
{#if !items.length}
  {#if lib.q.trim()}<Empty icon="magnifying-glass" title="No downloads match" />
  {:else}<Empty icon="download-simple" title="Nothing downloaded yet" text="Files you download show up here with their progress. Open them or show them in their folder." />{/if}
{:else}
  <div class="list">
    {#each items as d (d.id)}
      <div class="entry dl {d.state}" role="listitem" ondblclick={() => { if (d.state === "complete") api("download_open", { id: d.id }); }}>
        <span class="fav"><Icon name={d.state === "complete" ? "file" : d.state === "in_progress" ? "download-simple" : "warning"} cls="sm" /></span>
        <div class="txt">
          <div class="t">{d.name || "download"}</div><div class="u">{line(d)}</div>
          {#if d.state === "in_progress"}{@const pct = percent(d)}<div class="bar-prog" class:unknown={pct === null}><i style:width={pct === null ? "30%" : pct + "%"}></i></div>{/if}
        </div>
        <div class="acts">
          {#if d.state === "in_progress"}
            <button class="btn" onclick={() => { api(d.paused ? "download_resume" : "download_pause", { id: d.id }); refresh(300); }}><Icon name={d.paused ? "play" : "pause"} cls="sm" />{d.paused ? "Resume" : "Pause"}</button>
            <button class="btn" title="Remove from list" onclick={() => api("download_cancel", { id: d.id })}><Icon name="x" cls="sm" />Cancel</button>
          {:else}
            {#if d.state === "complete"}
              <button class="btn" onclick={() => api("download_open", { id: d.id })}>Open</button><button class="btn icon-only" aria-label="Show in folder" onclick={() => api("download_show", { id: d.id })}><Icon name="folder-open" cls="sm" /></button>
            {:else if d.url && /^https?:/.test(d.url)}
              <button class="btn" onclick={() => { api("download_retry", { id: d.id }); refresh(300); }}><Icon name="arrow-clockwise" cls="sm" />Retry</button>
            {/if}
            <button class="btn icon-only ghost" title="Remove from list" onclick={() => { api("download_remove", { id: d.id }); refresh(120); }}><Icon name="trash" cls="sm" /></button>
          {/if}
        </div>
      </div>
    {/each}
  </div>
{/if}
