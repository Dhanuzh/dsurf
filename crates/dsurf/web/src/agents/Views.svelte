<script lang="ts">
  // History, Schedules and the Activity log.
  import Icon from "../lib/Icon.svelte";
  import Btn from "./Btn.svelte";
  import TaskCard from "./TaskCard.svelte";
  import { api } from "../lib/bridge";
  import { ag, ago, host, switchTab, typeOf } from "./state.svelte";

  let { view }: { view: string } = $props();
  const all = $derived(ag.history);
  const list = $derived.by(() => {
    const ql = ag.q.toLowerCase();
    return all.filter((t) => (ag.filter === "all" || t.status === ag.filter) && (!ql || t.goal.toLowerCase().includes(ql) || (t.answer || "").toLowerCase().includes(ql)));
  });
  const liveIds = $derived(new Set(ag.live.map((t) => t.id)));
  const log = $derived(((ag.A && ag.A.log) || []).slice().reverse());
</script>

{#if view === "history"}
  <div class="lib-head">
    <h1>History</h1>
    <div class="seg">{#each [["all", "All"], ["done", "Done"], ["failed", "Failed"], ["stopped", "Stopped"]] as [id, label] (id)}<button aria-pressed={ag.filter === id} onclick={() => (ag.filter = id)}>{label}</button>{/each}</div>
    <input aria-label="Search runs" class="input" type="search" placeholder="Search runs" style:width="200px" bind:value={ag.q} />
    {#if all.length}<Btn cls="icon-btn danger" icon="broom" title="Clear history" onclick={() => { if (confirm("Clear the agent history?")) api("task_history_clear"); }} />{/if}
  </div>
  {#if !list.length}<div class="empty">{all.length ? "No runs match." : "Finished agent runs show up here, with their answers and steps."}</div>{/if}
  {#each list as t (t.id)}<TaskCard {t} live={liveIds.has(t.id)} />{/each}
{:else if view === "schedules"}
  <div class="lib-head"><h1>Schedules</h1></div>
  {#if !((ag.S && ag.S.schedules) || []).length}
    <div class="empty">Repeat an agent task: write it on the Overview, then choose Schedule…  For example, check a page for a price drop every day.</div>
  {:else}
    <div class="list">
      {#each ag.S.schedules as s (s.id)}
        {@const tg = typeOf(s.goal)}
        <div class="entry">
          <span class="fav"><Icon name="timer" cls="sm" /></span>
          <div class="txt"><div class="t">{tg[1]}</div><div class="u">{tg[0][0] === "general" ? "" : tg[0][1] + " · "}every {s.every} · next in {s.next_in_minutes} min · {host(s.url) || s.url}</div></div>
          <Btn label="Run now" icon="play" onclick={() => { api("schedule_run", { schedule: s.id }); switchTab("overview"); }} />
          <Btn cls="icon-btn danger" icon="trash" title="Remove schedule" onclick={() => api("schedule_remove", { schedule: s.id })} />
        </div>
      {/each}
    </div>
  {/if}
{:else}
  <div class="lib-head"><h1>Activity log</h1>{#if log.length}<Btn label="Clear" icon="broom" onclick={() => api("agent_log_clear")} />{/if}</div>
  <div class="ag-sub">Every page action taken by dsurf's agent and by connected tools such as dcode-ai.</div>
  {#if !log.length}<div class="empty">No agent actions yet.</div>
  {:else}
    <div class="list">
      {#each log as e, i (i)}
        <div class="entry">
          <span class="fav"><Icon name={e.who === "dsurf agent" ? "robot" : "terminal-window"} cls="sm" /></span>
          <div class="txt"><div class="t">{e.what}</div><div class="u">{e.who}{e.site ? " · " + e.site : ""}</div></div>
          <span class="ag-status {e.result === 'done' ? 'ok' : e.result === 'declined' || e.result === 'blocked' ? 'warn' : 'bad'}">{e.result}</span>
          <span class="when">{ago(e.at)}</span>
        </div>
      {/each}
    </div>
  {/if}
{/if}
