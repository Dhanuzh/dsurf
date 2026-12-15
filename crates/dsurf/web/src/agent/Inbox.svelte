<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import Markdown from "../lib/Markdown.svelte";
  import { api } from "../lib/bridge";
  import { pn } from "./state.svelte";

  const tasks = $derived((pn.S && pn.S.tasks) || []);
  const schedules = $derived((pn.S && pn.S.schedules) || []);
</script>

<button class="chip-btn center-link" onclick={() => api("open_agents")}><Icon name="robot" cls="sm" />Open Agent Center</button>
{#if schedules.length}
  <h3>Scheduled</h3>
  {#each schedules as sc (sc.id)}
    <div class="sched"><span class="g">{sc.goal}</span><span class="muted">every {sc.every} · next in {sc.next_in_minutes} min</span><button onclick={() => api("schedule_run", { schedule: sc.id })}>Run now</button><button title="Remove" aria-label="Remove" onclick={() => api("schedule_remove", { schedule: sc.id })}><Icon name="x" cls="sm" /></button></div>
  {/each}
  <h3>Tasks</h3>
{/if}
{#if !tasks.length}
  <div class="muted">No background tasks yet. Tick “Background” and send a task: it runs in the isolated agent profile while you keep browsing.</div>
{/if}
{#each tasks as t (t.id)}
  <div class="task" class:unread={t.unread}>
    <div class="head"><span class="goal">{t.goal}</span><span class="badge {t.status}">{t.status}</span></div>
    {#if t.steps.length}<details class="steps"><summary>{t.steps.length} steps</summary>{#each t.steps as s, i (i)}<div class="step">{s}</div>{/each}</details>{/if}
    {#if t.answer}<Markdown text={t.answer} cls="answer" />{/if}
    {#if t.approval}
      <div class="approval">
        <div class="q">This task wants to:</div><div>{t.approval}</div>
        <div class="btns">
          <button class="allow" onclick={() => api("task_approve", { task: t.id, allow: true })}>Allow</button>
          {#if t.approval_always}<button class="allow" title="Don't ask again for this kind of action" onclick={() => api("task_approve", { task: t.id, allow: true, always: true })}>Always allow</button>{/if}
          <button onclick={() => api("task_approve", { task: t.id, allow: false })}>Deny</button>
        </div>
      </div>
    {/if}
    <div class="actions">
      <button onclick={() => api("task_open", { task: t.id })}>Open tab</button>
      {#if t.status === "running"}<button onclick={() => api("task_stop", { task: t.id })}>Stop</button>{:else}<button onclick={() => api("task_dismiss", { task: t.id })}>Dismiss</button>{/if}
    </div>
  </div>
{/each}
