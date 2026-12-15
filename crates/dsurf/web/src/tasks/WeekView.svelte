<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import { api } from "../lib/bridge";
  import { day0, parseQuick, sorted, startOfWeek, tk, toggle, update, type Task } from "./state.svelte";

  const end = $derived.by(() => { const e = new Date(tk.weekStart); e.setDate(e.getDate() + 6); return e; });
  const days = $derived.by(() => {
    void tk.clock;
    const today = day0(new Date()).getTime();
    return Array.from({ length: 7 }, (_, i) => {
      const d = new Date(tk.weekStart); d.setDate(d.getDate() + i);
      const from = d.getTime() / 1000, to = from + 86400;
      return { d, today: d.getTime() === today, past: d.getTime() < today, items: sorted(tk.tasks.filter((t) => t.due >= from && t.due < to && (!t.done || t.completed))) };
    });
  });
  const undated = $derived(tk.tasks.filter((t) => !t.done && !t.due));
  let drop = $state(-1);
  const shift = (n: number) => { const d = new Date(tk.weekStart); d.setDate(d.getDate() + n); tk.weekStart = d; };
  // Drop a task on a day to move it there (same time of day).
  function dropOn(d: Date) {
    const t = tk.tasks.find((x) => x.id === tk.dragging);
    if (!t) return;
    const old = new Date((t.due || 0) * 1000);
    const nd = new Date(d); nd.setHours(t.due ? old.getHours() : 9, t.due ? old.getMinutes() : 0, 0, 0);
    update(t, { due: Math.floor(nd.getTime() / 1000) });
  }
  function addOn(e: KeyboardEvent, d: Date) {
    const add = e.currentTarget as HTMLInputElement;
    if (e.key !== "Enter" || !add.value.trim()) return;
    const p = parseQuick(add.value);
    const nd = new Date(d);
    if (p.due) { const pd = new Date(p.due * 1000); nd.setHours(pd.getHours(), pd.getMinutes(), 0, 0); } else nd.setHours(9, 0, 0, 0);
    api("task_add", { text: p.text, due: Math.floor(nd.getTime() / 1000), extra: { tags: p.tags, priority: p.priority, repeat: p.repeat } });
    add.value = "";
  }
  const at9 = (t: Task) => { const x = new Date(t.due * 1000); return x.getHours() === 9 && x.getMinutes() === 0; };
</script>

<div class="lib-head">
  <h1>{tk.weekStart.toLocaleDateString(undefined, { month: "short", day: "numeric" })} – {end.toLocaleDateString(undefined, { month: "short", day: "numeric" })}</h1>
  <button class="icon-btn" title="Previous week" aria-label="Previous week" onclick={(e) => { e.stopPropagation(); shift(-7); }}><Icon name="caret-left" cls="sm" /></button>
  <button class="btn small" onclick={(e) => { e.stopPropagation(); tk.weekStart = startOfWeek(new Date()); }}>This week</button>
  <button class="icon-btn" title="Next week" aria-label="Next week" onclick={(e) => { e.stopPropagation(); shift(7); }}><Icon name="caret-right" cls="sm" /></button>
</div>
<div class="tk-week">
  {#each days as day, i (i)}
    <div class="tk-day" class:today={day.today} class:past={day.past} class:drop={drop === i} role="list"
      ondragover={(e) => { if (tk.dragging) { e.preventDefault(); drop = i; } }} ondragleave={() => { if (drop === i) drop = -1; }}
      ondrop={(e) => { e.preventDefault(); drop = -1; dropOn(day.d); }}>
      <div class="tk-dayh"><span class="wd">{day.d.toLocaleDateString(undefined, { weekday: "short" })}</span><span class="dn">{day.d.getDate()}</span></div>
      {#each day.items as t (t.id)}
        <div class="tk-card p{t.priority || 0}" class:done={t.done} draggable={!t.done} role="button" tabindex="-1"
          ondragstart={() => (tk.dragging = t.id)} ondragend={() => (tk.dragging = null)} onclick={() => (tk.selected = t.id)} onkeydown={() => {}}>
          <button class="tk-check p{t.priority || 0}" role="checkbox" aria-checked={!!t.done} aria-label="Done" onclick={(e) => { e.stopPropagation(); toggle(t); }}><Icon name="check" cls="sm" /></button>
          <div class="tt">{t.text}</div>
          {#if !at9(t)}<span class="tm">{new Date(t.due * 1000).toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" })}</span>{/if}
        </div>
      {/each}
      <input class="tk-dayadd" placeholder="+ Add" aria-label="Add a task on {day.d.toDateString()}" onkeydown={(e) => addOn(e, day.d)} />
    </div>
  {/each}
</div>
{#if undated.length}
  <div class="day"><span>No date: drag onto a day</span><span class="tk-n">{undated.length}</span></div>
  <div class="tk-undated">
    {#each sorted(undated).slice(0, 40) as t (t.id)}
      <div class="tk-pill" draggable="true" role="button" tabindex="-1" ondragstart={() => (tk.dragging = t.id)} ondragend={() => (tk.dragging = null)} onclick={() => (tk.selected = t.id)} onkeydown={() => {}}>{t.text}</div>
    {/each}
  </div>
{/if}
