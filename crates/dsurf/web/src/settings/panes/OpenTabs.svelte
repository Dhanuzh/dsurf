<script lang="ts">
  // Every open tab with its memory and last use. Tabs are only unloaded or
  // closed from here when the user picks them.
  import Row from "../ui/Row.svelte";
  import Toggle from "../ui/Toggle.svelte";
  import Confirm from "../ui/Confirm.svelte";
  import Fav from "../../lib/Fav.svelte";
  import { app } from "../state.svelte";
  import { api } from "../../lib/bridge";
  import { words } from "../../lib/actions";
  import { onMount } from "svelte";

  const WEEK = 7 * 86400;
  let sort = $state<"mem" | "idle" | "cpu">("mem");
  onMount(() => {
    const ask = () => { api("tab_list"); api("sound_list"); };
    ask();
    const t = setInterval(() => { if (!document.hidden) ask(); }, 3000);
    return () => clearInterval(t);
  });

  const all = $derived(app.tabs || []);
  const list = $derived([...all].sort((a, b) => (sort === "cpu" ? (b.cpu || 0) - (a.cpu || 0) : sort === "mem" ? (b.mem || 0) - (a.mem || 0) : b.idle - a.idle) || a.id - b.id));
  const total = $derived(all.reduce((n, t) => n + (t.mem || 0), 0));
  const stale = $derived(all.filter((t) => t.loose && t.idle > WEEK && !t.playing && !t.call));

  const size = (mb: number) => (mb >= 1024 ? `${(mb / 1024).toFixed(1)} GB` : `${mb} MB`);
  function ago(s: number): string {
    if (s < 60) return "just now";
    if (s < 3600) return `${Math.floor(s / 60)} min ago`;
    if (s < 86400) return `${Math.floor(s / 3600)} h ago`;
    const d = Math.floor(s / 86400);
    return d === 1 ? "yesterday" : `${d} days ago`;
  }
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  function about(t: any): string {
    const asleep = t.lifecycle === "discarded";
    return [
      asleep ? "Unloaded" : t.mem ? size(t.mem) : "Memory not measured yet",
      typeof t.cpu === "number" ? `${t.cpu < 0.1 ? "0" : t.cpu.toFixed(1)}% processor` : "",
      t.call ? "In a call" : t.playing ? "Playing sound" : "",
      t.visible ? "On screen" : t.idle ? `Used ${ago(t.idle)}` : "",
      t.space,
    ].filter(Boolean).join(" · ");
  }
</script>

<p class="lead">What your open tabs use. dsurf does not unload or close any of these by itself unless you turned that on in Tab Management.</p>
{#if stale.length}
  <h2>Unused for a week</h2>
  <div class="group">
    <Row title={`${stale.length} tab${stale.length === 1 ? "" : "s"} not looked at for 7 days or more`} desc="Pinned tabs, Essentials and tabs in folders are not counted. Closed tabs can be opened again from Library › Recently closed." k="declutter old unused close tabs week">
      <button class="btn" onclick={() => (sort = "idle")}>Show them first</button>
      {#key stale.length}
        <Confirm label={stale.length === 1 ? "Close it" : `Close all ${stale.length}`} ask="Sure?" onconfirm={() => api("tabs_close", { tabs: stale.map((t) => t.id) })} />
      {/key}
    </Row>
  </div>
{/if}
{#if app.sounds.length}
  <h2>Sound</h2>
  <div class="group">
    {#each app.sounds as t (t.id)}
      <div class="row tabrow" use:words={[`${t.title} ${t.url} sound volume mute`, app.query]}>
        <Fav url={t.url} />
        <div class="label"><div class="t" title={t.url}>{t.title || t.url}</div><div class="d">{t.muted ? "Muted" : t.playing ? "Playing" : "Turned down"}</div></div>
        <div class="ctl">
          <input class="range" type="range" min="0" max="100" step="5" value={t.volume} aria-label={`Volume of ${t.title}`} title={`${t.volume}%`} style:--fill={t.volume + "%"} oninput={(e) => { e.currentTarget.style.setProperty("--fill", e.currentTarget.value + "%"); api("sound_volume", { tab: t.id, volume: Number(e.currentTarget.value) }); }} />
          <button class="btn" onclick={() => { api("media_mute", { tab: t.id }); api("sound_list"); }}>{t.muted ? "Unmute" : "Mute"}</button>
        </div>
      </div>
    {/each}
  </div>
{/if}
<div class="head">
  <h2>{all.length} open tab{all.length === 1 ? "" : "s"}{total ? ` · ${size(total)}` : ""}</h2>
  <div class="seg" role="group" aria-label="Sort by">
    <button class="btn" aria-pressed={sort === "cpu"} onclick={() => (sort = "cpu")}>Most processor</button>
    <button class="btn" aria-pressed={sort === "mem"} onclick={() => (sort = "mem")}>Most memory</button>
    <button class="btn" aria-pressed={sort === "idle"} onclick={() => (sort = "idle")}>Longest unused</button>
  </div>
</div>
<div class="group">
  {#each list as t (t.id)}
    <div class="row tabrow" use:words={[`${t.title} ${t.url} open tabs memory unload`, app.query]}>
      <Fav url={t.url} />
      <div class="label">
        <div class="t" title={t.url}>{t.title || t.url}</div>
        <div class="d">{about(t)}</div>
      </div>
      <div class="ctl">
        <button class="btn" disabled={t.visible || t.call || t.lifecycle === "discarded"}
          title={t.visible ? "This tab is on screen" : t.call ? "This tab is in a call" : "Free its memory; it reloads when you open it"}
          onclick={() => api("tabs_unload", { tabs: [t.id] })}>Unload</button>
        <button class="btn" disabled={t.call} title={t.call ? "This tab is in a call" : "Close this tab"} onclick={() => api("tabs_close", { tabs: [t.id] })}>Close</button>
      </div>
    </div>
  {/each}
</div>
<p class="muted">Processor use is that of the last few seconds; memory is read every 20 seconds while dsurf is in front. An unloaded tab loads again when you open it, so text typed in it and not sent is lost.</p>
<div class="group">
  <Toggle key="stale_tip" title="Tell me about tabs unused for a week" desc="At most once every three days, when there are three or more. Nothing is closed unless you say so." />
</div>

<style>
  .head { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
  .seg { display: flex; gap: 6px; }
  .seg .btn[aria-pressed="true"] { background: var(--active); }
  .tabrow .t { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .tabrow :global(.fav) { width: 18px; height: 18px; flex: none; display: grid; place-items: center; }
  .tabrow :global(.fav img) { width: 16px; height: 16px; }
</style>
