<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import { PRIO_NAME, REPEAT_LABEL, nowS, tk, toggle, update, visible, type Task } from "./state.svelte";

  let { t }: { t: Task } = $props();
  const late = $derived(!t.done && t.due && t.due < nowS());
  const subs = $derived(t.subtasks || []);
  let dragging = $state(false);
  let drop = $state(false);
  function dropHere(e: DragEvent) {
    e.preventDefault();
    drop = false;
    if (tk.sort !== "manual") return;
    const list = visible();
    const moving = tk.tasks.find((x) => x.id === tk.dragging);
    const i = list.findIndex((x) => x.id === t.id);
    if (!moving || i < 0) return;
    // Place before the drop target: halfway between it and the one above.
    const above = list[i - 1] && list[i - 1].id !== moving.id ? list[i - 1] : null;
    const o = (x: Task) => x.order || x.id;
    update(moving, { order: above ? (o(above) + o(t)) / 2 : o(t) - 1 });
  }
</script>

<div class="tk-row" class:done={t.done} class:late class:sel={tk.selected === t.id} class:cur={tk.cursor === t.id} class:completing={tk.completing.includes(t.id)} class:dragging class:drop
  data-id={t.id} tabindex="-1" role="button" draggable={!t.done}
  onclick={() => { tk.selected = t.id; tk.cursor = t.id; }} onkeydown={() => {}}
  ondragstart={(e) => { tk.dragging = t.id; e.dataTransfer!.effectAllowed = "move"; dragging = true; }}
  ondragend={() => { tk.dragging = null; dragging = false; drop = false; }}
  ondragover={(e) => { if (tk.dragging && tk.dragging !== t.id && tk.sort === "manual") { e.preventDefault(); drop = true; } }}
  ondragleave={() => (drop = false)} ondrop={dropHere}>
  <button class="tk-check p{t.priority || 0}" role="checkbox" aria-checked={!!t.done} aria-label={t.done ? "Mark as not done" : "Mark as done"} onclick={(e) => { e.stopPropagation(); toggle(t); }}><Icon name="check" cls="sm" /></button>
  <div class="tk-body">
    <div class="tk-text">{t.text}</div>
    {#if t.due || t.repeat || subs.length || t.notes || t.url || (t.list && !tk.scope.startsWith("list:")) || (t.tags || []).length}
      <div class="tk-meta">
        {#if t.due}<span class={late ? "late" : ""}><Icon name="calendar-blank" cls="sm" />{dsurfWhen.label(t.due)}</span>{/if}
        {#if t.repeat}<span title={REPEAT_LABEL[t.repeat]}><Icon name="arrows-clockwise" cls="sm" /></span>{/if}
        {#if subs.length}<span><Icon name="list-checks" cls="sm" />{subs.filter((s: Task) => s.done).length}/{subs.length}</span>{/if}
        {#if t.notes}<span title="Has notes"><Icon name="note" cls="sm" /></span>{/if}
        {#if t.url}<span class="tk-link"><Icon name="link-simple" cls="sm" />{t.url.startsWith("work:") ? "Work" : t.url.replace(/^https?:\/\/(www\.)?/, "").split("/")[0]}</span>{/if}
        {#if t.list && !tk.scope.startsWith("list:")}<span><Icon name="list-checks" cls="sm" />{t.list}</span>{/if}
        {#each t.tags || [] as g (g)}<span class="tk-tag">#{g}</span>{/each}
      </div>
    {/if}
  </div>
  {#if t.priority}<span class="tk-flag p{t.priority}" title="{PRIO_NAME[t.priority]} priority"><Icon name="flag" cls="sm" /></span>{/if}
</div>
