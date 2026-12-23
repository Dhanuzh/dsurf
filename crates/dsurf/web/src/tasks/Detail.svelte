<script lang="ts">
  import { tick } from "svelte";
  import Icon from "../lib/Icon.svelte";
  import { api } from "../lib/bridge";
  import { allLists, tk, toast, toggle, update, type Task } from "./state.svelte";

  let { t }: { t: Task } = $props();
  let titleEl: HTMLTextAreaElement;
  let subsBox: HTMLDivElement;
  let tagsBox: HTMLDivElement;
  let notesTimer = 0;
  /** Notes being typed: kept while the field has focus, so a push does not undo them. */
  let notesDraft = $state<string | null>(null);
  const st = $derived<Task[]>(t.subtasks || []);
  const hist = $derived([...(t.history || [])].reverse().slice(0, 8));

  function toLocalInput(secs: number) {
    if (!secs) return "";
    const d = new Date(secs * 1000);
    const p = (n: number) => String(n).padStart(2, "0");
    return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}T${p(d.getHours())}:${p(d.getMinutes())}`;
  }
  $effect(() => { void t.text; tick().then(() => { titleEl.style.height = "auto"; titleEl.style.height = titleEl.scrollHeight + "px"; }); });
  function openLink(e: MouseEvent) {
    e.preventDefault();
    if (t.url.startsWith("work:")) { api("open_work"); api("work_select", { work: Number(t.url.slice(5)) }); }
    else api("open_url", { url: t.url, new_tab: true });
  }
  const refocus = (box: HTMLElement, sel: string) => setTimeout(() => (box.querySelector(sel) as HTMLElement | null)?.focus(), 0);
</script>

{#snippet field(label: string, body: import("svelte").Snippet)}<label class="tk-field"><span class="fl">{label}</span>{@render body()}</label>{/snippet}

<div class="tk-dtop">
  <button class="tk-check p{t.priority || 0}" role="checkbox" aria-checked={!!t.done} aria-label="Done" onclick={() => toggle(t)}><Icon name="check" cls="sm" /></button>
  <textarea class="tk-title" rows="1" aria-label="Task" value={t.text} bind:this={titleEl}
    onchange={(e) => { const v = e.currentTarget.value.trim(); if (v) update(t, { text: v }); }}
    onkeydown={(e) => { if (e.key === "Enter") { e.preventDefault(); e.currentTarget.blur(); } }}></textarea>
  <button class="icon-btn" title="Close details" aria-label="Close details" onclick={(e) => { e.stopPropagation(); tk.selected = null; }}><Icon name="x" cls="sm" /></button>
</div>
{#snippet due()}
  <div class="tk-inline">
    <input aria-label="Due" class="input" type="datetime-local" value={toLocalInput(t.due)} onchange={(e) => update(t, { due: e.currentTarget.value ? Math.floor(new Date(e.currentTarget.value).getTime() / 1000) : 0 })} />
    {#each [["Today", 0], ["Tomorrow", 1], ["Next week", 7]] as [label, add] (label)}
      <button class="btn ghost small" onclick={(e) => { e.stopPropagation(); const d = new Date(); d.setDate(d.getDate() + Number(add)); d.setHours(add === 0 ? 18 : 9, 0, 0, 0); update(t, { due: Math.floor(d.getTime() / 1000) }); }}>{label}</button>
    {/each}
    {#if t.due}<button class="icon-btn" title="Remove date" aria-label="Remove date" onclick={(e) => { e.stopPropagation(); update(t, { due: 0 }); }}><Icon name="x" cls="sm" /></button>{/if}
  </div>
{/snippet}
{@render field("Due", due)}
{#snippet rep()}
  <select aria-label="Repeat" class="input" value={t.repeat || ""} onchange={(e) => update(t, { repeat: e.currentTarget.value })}>
    {#each [["", "Does not repeat"], ["daily", "Every day"], ["weekdays", "Every weekday"], ["weekly", "Every week"], ["monthly", "Every month"]] as [v, label] (v)}<option value={v}>{label}</option>{/each}
  </select>
{/snippet}
{@render field("Repeat", rep)}
{#snippet prio()}
  <div class="seg">{#each [[0, "None"], [1, "Low"], [2, "Medium"], [3, "High"]] as [v, label] (v)}<button aria-pressed={(t.priority || 0) === v} onclick={() => update(t, { priority: v })}>{label}</button>{/each}</div>
{/snippet}
{@render field("Priority", prio)}
{#snippet list()}
  <select aria-label="List" class="input" value={t.list || ""} onchange={(e) => update(t, { list: e.currentTarget.value })}>
    {#each [{ name: "" }, ...allLists()] as l (l.name)}<option value={l.name}>{l.name || "Inbox"}</option>{/each}
  </select>
{/snippet}
{@render field("List", list)}
{#snippet tags()}
  <div class="tk-tags" bind:this={tagsBox}>
    {#each t.tags || [] as g (g)}
      <span class="tk-tag removable">#{g}<button class="tk-x" title="Remove {g}" aria-label="Remove {g}" onclick={(e) => { e.stopPropagation(); update(t, { tags: t.tags.filter((y: string) => y !== g) }); }}><Icon name="x" cls="sm" /></button></span>
    {/each}
    <input class="tk-tagadd" placeholder="Add tag" aria-label="Add tag" onkeydown={(e) => {
      const a = e.currentTarget;
      if ((e.key === "Enter" || e.key === ",") && a.value.trim()) {
        e.preventDefault();
        update(t, { tags: [...(t.tags || []), a.value.trim().replace(/^#/, "").toLowerCase()] });
        a.value = "";
        refocus(tagsBox, ".tk-tagadd");
      }
    }} />
  </div>
{/snippet}
{@render field("Tags", tags)}
{#snippet steps()}
  <div class="tk-subs" bind:this={subsBox}>
    {#each st as s (s.id)}
      <div class="tk-sub" class:done={s.done}>
        <input type="checkbox" checked={s.done} aria-label={s.text} onchange={(e) => update(t, { subtasks: st.map((x) => (x.id === s.id ? { ...x, done: e.currentTarget.checked } : x)) })} />
        <input aria-label="Subtask" class="tk-subtext" value={s.text} onchange={(e) => { const v = e.currentTarget.value; update(t, { subtasks: v.trim() ? st.map((x) => (x.id === s.id ? { ...x, text: v } : x)) : st.filter((x) => x.id !== s.id) }); }} />
        <button class="icon-btn tk-subx" title="Delete step" aria-label="Delete step" onclick={(e) => { e.stopPropagation(); update(t, { subtasks: st.filter((x) => x.id !== s.id) }); }}><Icon name="x" cls="sm" /></button>
      </div>
    {/each}
    <input class="tk-subadd" placeholder="+ Add a step" aria-label="Add a step" onkeydown={(e) => {
      const a = e.currentTarget;
      if (e.key !== "Enter" || !a.value.trim()) return;
      update(t, { subtasks: [...st, { id: Date.now(), text: a.value.trim(), done: false }] });
      a.value = "";
      refocus(subsBox, ".tk-subadd");
    }} />
  </div>
{/snippet}
{@render field("Steps", steps)}
{#snippet notes()}
  <textarea aria-label="Notes" class="input tk-notes" placeholder="Notes (Markdown)" value={notesDraft ?? (t.notes || "")} onblur={() => (notesDraft = null)}
    oninput={(e) => { const v = e.currentTarget.value; notesDraft = v; clearTimeout(notesTimer); notesTimer = window.setTimeout(() => { t.notes = v; api("task_update", { id: t.id, patch: { notes: v } }); }, 600); }}></textarea>
{/snippet}
{@render field("Notes", notes)}
{#if t.url}
  {#snippet link()}
    <div class="tk-inline"><Icon name="link-simple" cls="sm" /><a class="tk-url" href="#top" onclick={openLink}>{t.url.startsWith("work:") ? "Work canvas" : t.url}</a>
      <button class="icon-btn" title="Remove link" aria-label="Remove link" onclick={(e) => { e.stopPropagation(); update(t, { url: "" }); }}><Icon name="x" cls="sm" /></button></div>
  {/snippet}
  {@render field("Link", link)}
{/if}
{#if hist.length}
  {#snippet history()}
    <div class="tk-hist">{#each hist as [at, what], i (i)}<div>{what} · {new Date(at * 1000).toLocaleString(undefined, { month: "short", day: "numeric", hour: "numeric", minute: "2-digit" })}</div>{/each}</div>
  {/snippet}
  {@render field("History", history)}
{/if}
<button class="btn danger small" onclick={(e) => { e.stopPropagation(); api("task_delete", { id: t.id }); tk.selected = null; toast("Task deleted"); }}><Icon name="trash" cls="sm" />Delete task</button>
