<script lang="ts">
  import Row from "../ui/Row.svelte";
  import Toggle from "../ui/Toggle.svelte";
  import Seg from "../ui/Seg.svelte";
  import { app } from "../state.svelte";
  import { api } from "../../lib/bridge";
  import { words } from "../../lib/actions";
  import { onMount } from "svelte";

  // Camera, microphone, location, notifications… sites were allowed or blocked.
  onMount(() => api("site_permissions_get"));
  const MODES: [string, string][] = [["off", "Off"], ["standard", "Standard"], ["aggressive", "Aggressive"]];
</script>

<h2>Shields</h2>
<div class="group">
  <Seg key="shields_default" title="Blocking for all sites" desc="Standard blocks ads and trackers; Aggressive also blocks first-party trackers and more scripts." options={MODES} />
</div>
<h2>Site settings</h2>
<div class="group">
  {#if !app.D.shields.enabled}<div class="empty">Shields are off for this run (--shields=off).</div>
  {:else if !app.D.shields.sites.length}<div class="empty">No site has its own setting. Change one from the shield button in the sidebar.</div>{/if}
  {#each app.D.shields.sites as s (s.host)}
    <div class="item-row" use:words={["shields site " + s.host, app.query]}>
      <span class="grow">{s.host}</span>
      <select class="input" onchange={(e) => api("shields_set_host", { host: s.host, mode: e.currentTarget.value })}>
        {#each MODES as [v, l] (v)}<option value={v} selected={s.mode === v}>{l}</option>{/each}
      </select>
      <button class="btn" onclick={() => api("shields_set_host", { host: s.host, mode: "" })}>Remove</button>
    </div>
  {/each}
</div>
<h2>Site permissions</h2>
<div class="group" id="site-perms">
  {#if app.sitePerms === null}
    <Row title="Loading…" />
  {:else if !app.sitePerms.length}
    <Row title="No site has been allowed or blocked anything yet" desc="Sites ask when they want your camera, microphone, location or notifications; your answers show up here." />
  {:else}
    {#each app.sitePerms as p (p.origin + p.kind)}
      <Row title={p.origin.replace(/^https?:\/\//, "")} desc={p.kind[0].toUpperCase() + p.kind.slice(1)}>
        <select class="input" onchange={(e) => api("site_permission_set", { origin: p.origin, kind: p.kind, state: e.currentTarget.value })}>
          {#each [["allow", "Allow"], ["block", "Block"], ["ask", "Ask again"]] as [v, t] (v)}<option value={v} selected={v === p.state}>{t}</option>{/each}
        </select>
      </Row>
    {/each}
  {/if}
</div>
<h2>History</h2>
<div class="group">
  <Row title="Clear history" desc="Forget pages visited in the last…" k="clear history forget browsing data">
    {#each [[1, "Hour"], [24, "Day"], [168, "Week"], [0, "Everything"]] as [h, t] (h)}
      <button class={h === 0 ? "btn danger" : "btn"} onclick={() => api("history_clear_range", { hours: h })}>{t}</button>
    {/each}
  </Row>
  <Toggle key="clear_history_on_exit" title="Clear history when dsurf closes" />
</div>
