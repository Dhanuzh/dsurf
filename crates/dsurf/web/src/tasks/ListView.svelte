<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import Row from "./Row.svelte";
  import { api } from "../lib/bridge";
  import { PRIO_NAME, REPEAT_LABEL, day0, listOfScope, parseQuick, persist, scopeName, tk, visible, type Task } from "./state.svelte";

  let quick = $state("");
  const p = $derived(quick.trim() ? parseQuick(quick) : null);
  const list = $derived(visible());
  // Today and All: overdue first, then the rest. Upcoming: by day.
  const groups = $derived.by(() => {
    const out: { name: string; cls: string; items: Task[]; head: boolean }[] = [];
    if (tk.scope === "today" || tk.scope === "all") {
      const late = list.filter((t) => t.due && t.due < day0(new Date()).getTime() / 1000);
      const rest = list.filter((t) => !late.includes(t));
      if (late.length) out.push({ name: "Overdue", cls: "late", items: late, head: true });
      if (rest.length) out.push({ name: tk.scope === "today" ? "Today" : "Open", cls: "", items: rest, head: late.length > 0 });
    } else if (tk.scope === "upcoming") {
      for (const t of list) {
        const d = new Date(t.due * 1000);
        const name = d.toLocaleDateString(undefined, { weekday: "long", month: "short", day: "numeric" });
        if (!out.length || out[out.length - 1].name !== name) out.push({ name, cls: "", items: [], head: true });
        out[out.length - 1].items.push(t);
      }
    } else out.push({ name: "", cls: "", items: list, head: false });
    return out;
  });
  function add(e: SubmitEvent) {
    e.preventDefault();
    if (!quick.trim()) return;
    const q = parseQuick(quick);
    const extra: Record<string, unknown> = { tags: q.tags, priority: q.priority, repeat: q.repeat };
    const l = listOfScope();
    if (l) extra.list = l;
    if (tk.scope.startsWith("tag:") && !q.tags.includes(tk.scope.slice(4))) q.tags.push(tk.scope.slice(4));
    let due = q.due;
    if (!due && tk.scope === "today") { const d = new Date(); d.setHours(18, 0, 0, 0); due = Math.floor(d.getTime() / 1000); }
    api("task_add", { text: q.text, due, extra });
    quick = "";
  }
</script>

{#snippet chip(icon: string, text: string, cls = "")}<span class="tk-chip {cls}"><Icon name={icon} cls="sm" />{text}</span>{/snippet}

<div class="lib-head">
  <h1>{scopeName()}</h1>
  <input aria-label="Search tasks" class="input" type="search" id="search" placeholder="Search tasks" style:width="180px" bind:value={tk.q} />
  {#if tk.scope !== "done"}
    <select class="input tk-sort" aria-label="Sort" value={tk.sort} onchange={(e) => { tk.sort = e.currentTarget.value; persist(); }}>
      {#each [["smart", "Smart order"], ["due", "Due date"], ["priority", "Priority"], ["manual", "My order (drag)"], ["created", "Newest first"]] as [v, label] (v)}<option value={v}>{label}</option>{/each}
    </select>
  {:else if list.length}
    <button class="btn small" onclick={(e) => { e.stopPropagation(); if (confirm("Delete all completed tasks?")) api("tasks_clear_done"); }}><Icon name="broom" cls="sm" />Clear completed</button>
  {/if}
</div>
{#if tk.scope !== "done"}
  <form class="tk-add" onsubmit={add}>
    <span class="tk-add-ic"><Icon name="plus" cls="sm" /></span>
    <input class="input" id="quick" placeholder="Add a task: “Review the PR friday 3pm #work !high every week”" aria-label="New task" bind:value={quick} />
  </form>
  <div class="tk-chips">
    {#if p}
      {#if p.due}{@render chip("calendar-blank", dsurfWhen.label(p.due))}{/if}
      {#if p.repeat}{@render chip("arrows-clockwise", REPEAT_LABEL[p.repeat])}{/if}
      {#if p.priority}{@render chip("flag", PRIO_NAME[p.priority], "p" + p.priority)}{/if}
      {#each p.tags as g (g)}{@render chip("hash", g)}{/each}
      {#if listOfScope()}{@render chip("list-checks", listOfScope())}{/if}
    {/if}
  </div>
{/if}
{#if !list.length}
  <div class="tk-empty">
    <Icon name={tk.scope === "done" ? "check-circle" : "sun-horizon"} cls="xl" />
    <div>{tk.q ? "No tasks match." : tk.scope === "today" ? "Nothing due today." : tk.scope === "done" ? "No completed tasks yet." : "No tasks here."}</div>
    <div class="muted">{tk.q ? "" : "Write tasks the way you would say them; dates, #tags, !priority and “every week” are understood."}</div>
  </div>
{:else}
  {#each groups as g, gi (gi + g.name)}
    {#if g.head}<div class="day {g.cls}"><span>{g.name}</span><span class="tk-n">{g.items.length}</span></div>{/if}
    <div class="tk-list">{#each g.items as t (t.id)}<Row {t} />{/each}</div>
  {/each}
{/if}
