<script lang="ts">
  // dsurf Agent Center: start agent tasks, watch the running ones (pause,
  // resume, stop, approve), and review finished runs, schedules and every
  // page action agents took.
  import { onMount } from "svelte";
  import Icon from "../lib/Icon.svelte";
  import Overview from "./Overview.svelte";
  import Views from "./Views.svelte";
  import { api } from "../lib/bridge";
  import { ag } from "./state.svelte";

  const TABS: [string, string, string, () => number][] = [
    ["overview", "squares-four", "Overview", () => ag.running.length + (ag.S && ag.S.agent && ag.S.agent.running ? 1 : 0)],
    ["history", "clock-counter-clockwise", "History", () => ag.history.length],
    ["schedules", "timer", "Schedules", () => ((ag.S && ag.S.schedules) || []).length],
    ["activity", "list-checks", "Activity log", () => ((ag.A && ag.A.log) || []).length],
  ];
  const ready = $derived(!!ag.S && !!ag.A);
  const model = $derived(ag.A ? ag.A.agent : null);
  // Running times tick.
  onMount(() => {
    const t = setInterval(() => { if (ag.tab === "overview" && ag.running.length) ag.now = Date.now() / 1000; }, 1000);
    return () => clearInterval(t);
  });
</script>

<svelte:document onkeydown={(e) => { if (e.key === "Escape") dsurfClosePage(api, true); }} />

<div class="grain"></div>
<header class="bar">
  <span class="logo"><Icon name="robot" /></span><span class="title">Agents</span>
  <span class="grow"></span>
  <button class="ag-model" id="model" title="Model and agent settings" onclick={() => { if (model) api("open_settings", { pane: "agent" }); }}>{#if model}<span class="dot {model.ready ? 'ok' : 'bad'}"></span><span>{model.ready ? model.model : "Set up a model"}</span>{/if}</button>
  <button class="icon-btn" id="close" title="Close (Esc)" aria-label="Close" onclick={() => dsurfClosePage(api)}><Icon name="x" /></button>
</header>
<div class="lib">
  <div class="lib-tabs" id="tabs" role="tablist" aria-orientation="vertical">
    {#if ready}
      {#each TABS as [id, icon, name, n] (id)}
        {@const c = n()}
        <button class="lib-tab" role="tab" aria-selected={id === ag.tab} onclick={() => { if (ag.tab !== id) { ag.tab = id; ag.q = ""; ag.switched++; } }}><span class="tic"><Icon name={icon} cls="sm" /></span><span>{name}</span><span class="n">{c ? String(c) : ""}</span></button>
      {/each}
      <span class="grow"></span>
      <div class="lib-foot"><span>Agents never see private windows. Sensitive steps wait for your OK.</span></div>
    {/if}
  </div>
  <div class="lib-main" id="main">
    {#key ag.switched}
      <div class="inner" class:anim-rise={ag.switched > 0} id="inner">{#if ready}{#if ag.tab === "overview"}<Overview />{:else}<Views view={ag.tab} />{/if}{/if}</div>
    {/key}
  </div>
</div>
<div id="toast" hidden={!ag.toast} role="status">{#if ag.toast}<Icon name="check-circle" cls="sm" /><span>{ag.toast}</span>{/if}</div>
