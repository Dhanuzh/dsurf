<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import Markdown from "../lib/Markdown.svelte";
  import { api } from "../lib/bridge";
  import { STATUS, WIDTH, cards, host, toast, wk, type Json } from "./state.svelte";

  let { n, work }: { n: Json; work: Json } = $props();
  let el: HTMLDivElement;
  $effect(() => { cards.set(n.id, el); return () => { if (cards.get(n.id) === el) cards.delete(n.id); }; });

  const KIND_ICON: Record<string, string> = { goal: "target", helper: "robot", source: "globe-simple", answer: "lightbulb", tasks: "list-checks" };
  const p = $derived(wk.pos[n.id] || [0, 0]);
  let favFailed = $state(false);
  const fav = $derived.by(() => { try { return new URL(n.url).origin + "/favicon.ico"; } catch { return ""; } });

  // Drag by the header; a drag is not a click.
  let d: { x: number; y: number; p: [number, number]; moved: boolean } | null = null;
  let dragging = $state(false);
  let dragged = false;
  function down(e: PointerEvent) {
    if (e.button !== 0 || (e.target as Element).closest("button, input, a")) return;
    d = { x: e.clientX, y: e.clientY, p: [...p] as [number, number], moved: false };
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  }
  function move(e: PointerEvent) {
    if (!d) return;
    const dx = (e.clientX - d.x) / wk.view.k, dy = (e.clientY - d.y) / wk.view.k;
    if (!d.moved && Math.hypot(dx, dy) < 4) return;
    d.moved = true;
    dragging = true;
    wk.moved[n.id] = [d.p[0] + dx, d.p[1] + dy];
  }
  function up() {
    if (!d) return;
    dragging = false;
    if (d.moved) {
      dragged = true;
      setTimeout(() => (dragged = false), 50);
      const at = wk.moved[n.id];
      api("work_move", { work: work.id, node: n.id, x: at[0], y: at[1] });
    }
    d = null;
  }
</script>

<div bind:this={el} class="card {n.kind}{n.status ? ' st-' + n.status : ''} enter" class:link={n.kind === "source"} class:dragging data-id={n.id}
  style:width="{WIDTH[n.kind]}px" style:transform="translate({p[0]}px, {p[1]}px)" title={n.kind === "source" ? n.url : undefined}
  role="presentation" onclick={() => { if (n.kind === "source" && !dragged) api("open_url", { url: n.url, new_tab: true }); }}>
  <div class="ch" role="presentation" onpointerdown={down} onpointermove={move} onpointerup={up}>
    {#if n.kind === "source" && fav && !favFailed}<img class="sfav" alt="" src={fav} onerror={() => (favFailed = true)} />
    {:else}<span class="kic" class:busy={n.kind === "helper" && n.status === "running"}><Icon name={n.kind === "helper" && n.status === "done" ? "check-circle" : KIND_ICON[n.kind] || "note"} cls="sm" /></span>{/if}
    <span class="ct">{n.kind === "source" ? n.title || host(n.url) : n.kind === "goal" ? "Goal" : n.title}</span>
    {#if n.kind === "helper"}<span class="chip {n.status}">{STATUS[n.status] || n.status}</span>{/if}
  </div>
  <div class="cb">
    {#if n.kind === "goal"}<p class="goal-text">{n.text}</p>{/if}
    {#if n.kind === "helper"}
      <p class="part">{n.text}</p>
      {#if n.steps.length}<ol class="steps">{#each n.steps.slice(-5) as s, i (i)}<li>{s}</li>{/each}</ol>{/if}
      {#if n.url && wk.open[n.id]}<Markdown text={n.url} cls="finding" />{/if}
      {#if n.task || n.url}
        <div class="acts">
          {#if n.task}<button class="btn small" onclick={() => api("work_watch", { task: n.task })}><Icon name="eye" cls="sm" />Watch</button>{/if}
          {#if n.url}<button class="btn small ghost" onclick={() => (wk.open[n.id] = !wk.open[n.id])}><Icon name="note" cls="sm" />Finding</button>{/if}
        </div>
      {/if}
    {/if}
    {#if n.kind === "source"}<div class="host">{host(n.url)}</div>{/if}
    {#if n.kind === "answer"}
      <Markdown text={n.text} />
      <div class="acts"><button class="btn small" onclick={() => navigator.clipboard.writeText(n.text).then(() => toast("Copied"), () => {})}><Icon name="copy" cls="sm" />Copy</button></div>
    {/if}
    {#if n.kind === "tasks"}
      <button class="btn small" onclick={() => api("work_tasks_add", { work: work.id })}><Icon name="check-square" cls="sm" />Add to my tasks</button>
      {#each n.items as [t, done], i (i)}
        <label class="task" class:done><input type="checkbox" checked={done} onchange={() => api("work_task_toggle", { work: work.id, index: i })} /><span>{t}</span></label>
      {/each}
    {/if}
  </div>
</div>
