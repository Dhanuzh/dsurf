<script lang="ts">
  import { onMount } from "svelte";
  import Icon from "../lib/Icon.svelte";
  import { api } from "../lib/bridge";
  import { dur, hub, type Json } from "./state.svelte";

  let now = $state(Math.floor(Date.now() / 1000));
  const f = $derived(hub.H.focus);
  const T = $derived(hub.H.time);
  const on = $derived(f.until > now);
  const left = $derived(f.until - now);
  // The round's clock; when it ends dsurf sends the panel again.
  onMount(() => {
    const t = setInterval(() => {
      now = Math.floor(Date.now() / 1000);
      if (f.until && f.until <= now && f.until > now - 1) api("hub_ready");
    }, 1000);
    return () => clearInterval(t);
  });
  function setSites(sites: string[]) {
    hub.H = { ...hub.H, focus: { ...f, sites } };
  }
  let site = $state("");
  const max = $derived(Math.max(1, ...T.today.map((x: Json) => x.secs)));
  const wmax = $derived(Math.max(1, ...T.week.map((d: Json) => d.secs)));
</script>

<div class="focus-card" class:on>
  {#if on}
    <div class="focus-label">Focus round</div>
    <div class="focus-time" id="focus-time">{Math.floor(left / 60)}:{String(left % 60).padStart(2, "0")}</div>
    <div class="muted">{f.sites.length} site{f.sites.length === 1 ? "" : "s"} paused until {new Date(f.until * 1000).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" })}</div>
    <button class="btn" onclick={() => api("focus_stop")}><Icon name="stop" cls="sm" />Stop</button>
  {:else}
    <div class="focus-label">Start a focus round</div>
    <div class="muted">The sites below stay closed until it ends.</div>
    <div class="focus-presets">{#each [25, 50, 90] as m (m)}<button class="btn primary" onclick={() => api("focus_start", { minutes: m, sites: f.sites })}>{m} min</button>{/each}</div>
  {/if}
</div>
<div class="task-group">Sites to pause</div>
<div class="site-chips">
  {#each f.sites as s (s)}
    <span class="site-chip">{s}<button aria-label="Remove {s}" onclick={() => { const sites = f.sites.filter((y: string) => y !== s); setSites(sites); if (on) api("focus_start", { minutes: Math.ceil(left / 60), sites }); }}><Icon name="x" cls="xs" /></button></span>
  {/each}
  <input aria-label="Add a site to block" class="input small" placeholder="Add a site…" bind:value={site} onkeydown={(e) => {
    if (e.key !== "Enter" || !site.trim()) return;
    const host = site.trim().replace(/^https?:\/\//, "").replace(/^www\./, "").split("/")[0].toLowerCase();
    if (!f.sites.includes(host)) setSites([...f.sites, host]);
    site = "";
  }} />
</div>
<div class="task-group">Today · {dur(T.total)}</div>
{#if !T.today.length}<div class="muted small pad">Time on sites shows up here as you browse (kept on this device only).</div>{/if}
{#each T.today as x (x.host)}
  <div class="time-row"><span class="th">{x.host}</span><div class="time-bar"><i style:width="{Math.max(3, (100 * x.secs) / max)}%"></i></div><span class="ts">{dur(x.secs)}</span></div>
{/each}
{#if T.week.length > 1}
  <div class="task-group">Last days</div>
  <div class="week">
    {#each [...T.week].reverse() as d (d.day)}
      <div class="wday" title="{d.day}: {dur(d.secs)}"><i style:height="{Math.max(4, (60 * d.secs) / wmax)}px"></i><span>{new Date(d.day + "T12:00").toLocaleDateString(undefined, { weekday: "narrow" })}</span></div>
    {/each}
  </div>
{/if}
