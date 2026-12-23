<script lang="ts">
  import { onMount } from "svelte";
  import Icon from "../lib/Icon.svelte";
  import { api } from "../lib/bridge";
  import { hub, type Json } from "./state.svelte";

  let text = $state("");
  let link = $state(false);
  let input: HTMLInputElement;
  const due = $derived(dsurfWhen.parse(text).due);
  onMount(() => { setTimeout(() => input.focus(), 30); });

  const groups = $derived.by(() => {
    const now = Math.floor(Date.now() / 1000);
    const endToday = Math.floor(new Date(new Date().setHours(23, 59, 59, 999)).getTime() / 1000);
    const defs: [string, (t: Json) => boolean][] = [
      ["Overdue", (t) => !t.done && t.due && t.due < now],
      ["Today", (t) => !t.done && t.due && t.due >= now && t.due <= endToday],
      ["Upcoming", (t) => !t.done && t.due > endToday],
      ["Someday", (t) => !t.done && !t.due],
      ["Done", (t) => t.done],
    ];
    return defs.map(([name, f]) => ({ name, items: hub.H.tasks.filter(f).sort((a: Json, b: Json) => (a.due || 9e12) - (b.due || 9e12)) })).filter((g) => g.items.length);
  });
  function add(e: SubmitEvent) {
    e.preventDefault();
    if (!text.trim()) return;
    const r = dsurfWhen.parse(text);
    api("task_add", { text: r.text, due: r.due, link });
    text = "";
  }
  function openLink(e: MouseEvent, url: string) {
    e.preventDefault();
    if (url.startsWith("work:")) { api("open_work"); api("work_select", { work: Number(url.slice(5)) }); }
    else api("open_url", { url, new_tab: true });
  }
</script>

<form class="task-add" onsubmit={add}>
  <input aria-label="Add a task" class="input" placeholder="Add a task… e.g. call Anna tomorrow 3pm" bind:this={input} bind:value={text} />
  <span class="due-chip" hidden={!due}>{due ? dsurfWhen.label(due) : ""}</span>
  <label class="link-toggle" title="Link the page you are on"><input type="checkbox" bind:checked={link} /><Icon name="link-simple" cls="sm" /></label>
</form>
<button class="btn ghost small hub-full" title="Lists, tags, steps, repeats and the week view" onclick={() => api("open_tasks")}><Icon name="arrow-square-out" cls="sm" />Open Tasks</button>
{#if !hub.H.tasks.length}
  <div class="hub-empty"><Icon name="check-square" cls="xl" /><div>Nothing to do.</div><div class="muted">Write tasks the way you would say them. Work's next steps can be added here too.</div></div>
{/if}
{#each groups as g (g.name)}
  <div class="task-group {g.name.toLowerCase()}"><span>{g.name}</span><span class="n">{g.items.length}</span>{#if g.name === "Done"}<span class="grow"></span><button class="btn ghost small" onclick={() => api("tasks_clear_done")}>Clear</button>{/if}</div>
  {#each g.items as t (t.id)}
    <div class="task-row" class:done={t.done} class:late={g.name === "Overdue"}>
      <input aria-label={"Done: " + t.text} type="checkbox" checked={t.done} onchange={() => api("task_toggle", { id: t.id, next_due: t.repeat && !t.done ? dsurfWhen.next(t.due, t.repeat) : undefined })} />
      <div class="tb">
        <div class="tt">{t.text}</div>
        {#if t.due || t.repeat || t.priority === 3 || (t.tags && t.tags.length) || (t.subtasks && t.subtasks.length) || t.url}
          <div class="tm">{#if t.due}<Icon name="calendar-blank" cls="xs" />{dsurfWhen.label(t.due)}{/if}{#if t.repeat}<Icon name="arrows-clockwise" cls="xs" />{/if}{#if t.priority === 3}<span class="hub-high">High</span>{/if}{#each t.tags || [] as tag (tag)}<span class="hub-tag">#{tag}</span>{/each}{#if t.subtasks && t.subtasks.length}{`${t.subtasks.filter((s: Json) => s.done).length}/${t.subtasks.length}`}{/if}{#if t.url}<a href="#top" onclick={(e) => openLink(e, t.url)}>{t.url.startsWith("work:") ? "Work" : t.url.replace(/^https?:\/\/(www\.)?/, "").slice(0, 40)}</a>{/if}</div>
        {/if}
      </div>
      <button class="icon-btn x" aria-label="Delete task" onclick={() => api("task_delete", { id: t.id })}><Icon name="x" cls="sm" /></button>
    </div>
  {/each}
{/each}
