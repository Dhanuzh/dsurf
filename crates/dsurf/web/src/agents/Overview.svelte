<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import Badge from "./Badge.svelte";
  import Btn from "./Btn.svelte";
  import TaskCard from "./TaskCard.svelte";
  import { api } from "../lib/bridge";
  import { TYPES, ag, switchTab, toast } from "./state.svelte";

  const d = ag.draft;
  let goalEl: HTMLTextAreaElement;
  const ready = $derived(!!(ag.A && ag.A.agent && ag.A.agent.ready));
  const blocked = $derived(!d.goal.trim() || !ready);
  const t = $derived(TYPES.find((x) => x[0] === d.type) || TYPES[0]);
  const fullGoal = () => t[3] + d.goal.trim();
  function start() {
    if (!d.goal.trim()) return;
    api("agent_run", { text: fullGoal(), background: true, url: d.url.trim(), agent_type: d.type });
    d.goal = "";
    toast("Agent started");
  }
  let menu = $state<{ top: number; left: number } | null>(null);
  function scheduleMenu(e: MouseEvent) {
    if (menu) { menu = null; return; }
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    menu = { top: r.bottom + 4, left: Math.max(8, r.right - 180) };
    setTimeout(() => document.addEventListener("click", () => (menu = null), { once: true }), 0);
  }
  const stats = $derived.by(() => {
    const day = Date.now() / 1000 - 86400;
    const today = ag.history.filter((x) => (x.finished || x.started) >= day);
    return [
      [ag.running.length + (ag.S && ag.S.agent && ag.S.agent.running ? 1 : 0), "Running", "run"],
      [ag.live.filter((x) => x.approval).length, "Waiting for you", "warn"],
      [today.filter((x) => x.status === "done").length, "Done today", "ok"],
      [today.filter((x) => x.status === "failed").length, "Failed today", "bad"],
    ] as [number, string, string][];
  });
  const waiting = $derived(ag.live.filter((x) => x.approval));
  const run = $derived(ag.running.filter((x) => !x.approval));
  const panel = $derived(ag.S && ag.S.agent && ag.S.agent.running ? ag.S.agent : null);
  const recent = $derived(ag.live.filter((x) => x.status !== "running").slice(0, 4));
</script>

<div class="lib-head"><h1>Agents</h1></div>
<div class="ag-stats">{#each stats as [n, label, cls] (label)}<div class="ag-stat {cls}"><b>{n}</b><span>{label}</span></div>{/each}</div>
<div class="ag-new">
  <div class="ag-types" role="radiogroup" aria-label="Agent type">
    {#each TYPES as [id, name, icon] (id)}
      <button class="ag-type" role="radio" aria-checked={d.type === id} onclick={() => { d.type = id; setTimeout(() => goalEl.focus(), 0); }}><Icon name={icon} cls="sm" />{name}</button>
    {/each}
  </div>
  <textarea class="input ag-goal" rows="2" placeholder={t[4]} aria-label="Goal" bind:this={goalEl} bind:value={d.goal}
    onkeydown={(e) => { if (e.key === "Enter" && (e.ctrlKey || e.metaKey) && !blocked) start(); }}></textarea>
  <div class="ag-row">
    <input class="input ag-url" placeholder="Start page (optional): a URL or search" aria-label="Start page" bind:value={d.url} />
    <Btn cls="btn" icon="timer" label="Schedule…" disabled={blocked} onclick={scheduleMenu} />
    <Btn cls="btn primary" icon="play" label="Run in background" disabled={blocked} onclick={start} />
  </div>
  {#if ag.A && !ready}
    <div class="ag-note"><Icon name="info" cls="sm" /><span>Agents need a model. Add a Claude API key or connect dcode-ai in Settings › AI Agent. </span><Btn cls="btn ghost small" label="Open settings" onclick={() => api("open_settings", { pane: "agent" })} /></div>
  {/if}
</div>
{#if waiting.length}
  <div class="day">Needs your OK</div>
  {#each waiting as x (x.id)}<TaskCard t={x} live={true} />{/each}
{/if}
<div class="day">Running</div>
{#if !run.length && !panel}<div class="empty">No agents are running. Describe a task above, or ask from the agent panel (Ctrl+Shift+E).</div>{/if}
{#if panel}
  <div class="ag-card {panel.paused ? 'paused' : 'running'}">
    <div class="ag-head">
      <span class="ag-ic"><Icon name="chats" cls="sm" /></span>
      <div class="ag-txt"><div class="ag-goal-t">Assistant panel</div><div class="ag-meta"><Badge st={panel.awaiting_approval ? "approval" : panel.paused ? "paused" : "running"} /><span>Working on the current tab</span></div></div>
      <div class="ag-acts">
        {#if panel.paused}<Btn label="Resume" icon="play" onclick={() => api("agent_resume")} />{:else}<Btn label="Pause" icon="pause" onclick={() => api("agent_pause")} />{/if}
        <Btn cls="icon-btn" icon="sidebar-simple" title="Show the panel" onclick={() => api("toggle_agent")} />
        <Btn cls="icon-btn danger" icon="stop" title="Stop" onclick={() => api("agent_stop")} />
      </div>
    </div>
  </div>
{/if}
{#each run as x (x.id)}<TaskCard t={x} live={true} />{/each}
{#if recent.length}
  <div class="day ag-dayrow"><span>Recently finished</span><Btn cls="btn ghost small" label="See all" onclick={() => switchTab("history")} /></div>
  {#each recent as x (x.id)}<TaskCard t={x} live={true} />{/each}
{/if}
{#if menu}
  <div class="menu-pop" style:top="{menu.top}px" style:left="{menu.left}px">
    {#each [["Every hour", 60], ["Every 6 hours", 360], ["Every day", 1440], ["Every week", 10080]] as [label, min] (min)}
      <button onclick={() => { api("schedule_add", { text: fullGoal(), every_minutes: min, url: d.url.trim() }); d.goal = ""; menu = null; switchTab("schedules"); }}>{label}</button>
    {/each}
  </div>
{/if}
