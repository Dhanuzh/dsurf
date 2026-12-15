<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import Markdown from "../lib/Markdown.svelte";
  import Badge from "./Badge.svelte";
  import Btn from "./Btn.svelte";
  import { api } from "../lib/bridge";
  import { KIND, ag, ago, dur, host, statusOf, toast, typeOf, type Json } from "./state.svelte";

  let { t, live }: { t: Json; live: boolean } = $props();
  const st = $derived(statusOf(t));
  const tg = $derived(typeOf(t.goal));
  const type = $derived(tg[0]);
  const kind = $derived(KIND[t.kind] || KIND.task);
  const steps = $derived<string[]>(t.steps || []);
  const expanded = $derived(!!ag.open[t.id]);
  function saveNote() {
    const text = `# ${tg[1].slice(0, 80)}\n\n${t.answer}\n\n---\nAgent run ${new Date((t.finished || t.started) * 1000).toLocaleString()}${t.url ? ` · started on ${t.url}` : ""}\n`;
    api("note_save", { name: "Untitled", text });
    toast("Saved to Notes");
  }
</script>

<div class="ag-card {st}">
  <div class="ag-head">
    <span class="ag-ic"><Icon name={type[2]} cls="sm" /></span>
    <div class="ag-txt">
      <div class="ag-goal-t">{tg[1]}</div>
      <div class="ag-meta">
        <Badge {st} /><span>{type[0] === "general" ? kind[0] : `${type[1]} · ${kind[0]}`}</span>
        {#if t.url && host(t.url)}<span>{host(t.url)}</span>{/if}
        {#if t.model}<span>{t.model}</span>{/if}
        {#if t.started}<span class="ag-time">{t.status === "running" ? dur(t.started) : `${ago(t.finished || t.started)} · took ${dur(t.started, t.finished)}`}</span>{/if}
      </div>
    </div>
    <div class="ag-acts">
      {#if live && t.status === "running"}
        {#if t.paused}<Btn label="Resume" icon="play" onclick={() => api("task_resume", { task: t.id })} />
        {:else}<Btn label="Pause" icon="pause" onclick={() => api("task_pause", { task: t.id })} />{/if}
        <Btn cls="icon-btn" icon="arrow-square-out" title="Show its tab" onclick={() => api("task_open", { task: t.id })} />
        <Btn cls="icon-btn danger" icon="stop" title="Stop" onclick={() => api("task_stop", { task: t.id })} />
      {:else}
        <Btn cls="icon-btn" icon="arrow-clockwise" title="Run again" onclick={() => api("task_retry", { task: t.id })} />
        {#if t.answer}<Btn cls="icon-btn" icon="note-pencil" title="Save answer as a note" onclick={saveNote} />{/if}
        <Btn cls="icon-btn" icon="x" title={live ? "Dismiss" : "Remove from history"} onclick={() => (live ? api("task_dismiss", { task: t.id }) : api("task_history_remove", { task: t.id }))} />
      {/if}
    </div>
  </div>
  {#if t.approval}
    <div class="ag-approval">
      <Icon name="hand-palm" cls="sm" /><span>{t.approval}</span>
      <Btn cls="btn primary small" label="Allow" onclick={() => api("task_approve", { task: t.id, allow: true })} />
      {#if t.approval_always}<Btn label="Always allow" onclick={() => api("task_approve", { task: t.id, allow: true, always: true })} />{/if}
      <Btn label="Deny" onclick={() => api("task_approve", { task: t.id, allow: false })} />
    </div>
  {/if}
  {#if t.status === "running" && steps.length}<div class="ag-now"><span class="ag-pulse"></span><span>{steps[steps.length - 1]}</span></div>{/if}
  {#if t.answer && t.status !== "running"}<div class="ag-answer md" class:clip={!expanded}><Markdown text={t.answer} /></div>{/if}
  {#if steps.length}
    <Btn cls="btn ghost small ag-more" icon={expanded ? "caret-up" : "caret-down"} label={expanded ? "Hide steps" : `${steps.length} step${steps.length > 1 ? "s" : ""}`} onclick={() => (ag.open[t.id] = !expanded)} />
    {#if expanded}<ol class="ag-steps">{#each steps as s, i (i)}<li>{s}</li>{/each}</ol>{/if}
  {/if}
</div>
