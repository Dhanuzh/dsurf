<script lang="ts">
  // dsurf Tasks: smart lists (Today, Upcoming, All, Overdue, Completed),
  // custom lists, tags, priorities, subtasks, repeats, a details pane and a
  // week view. Tasks are stored by the browser per profile.
  import { onMount, tick } from "svelte";
  import Icon from "../lib/Icon.svelte";
  import Nav from "./Nav.svelte";
  import ListView from "./ListView.svelte";
  import WeekView from "./WeekView.svelte";
  import Detail from "./Detail.svelte";
  import { api } from "../lib/bridge";
  import { persist, setView, tk, toast, toggle, update, visible } from "./state.svelte";

  const sel = $derived(tk.H ? tk.tasks.find((x) => x.id === tk.selected) : null);
  $effect(() => { document.body.classList.toggle("tk-compact", tk.compact); });
  onMount(() => {
    const t = setInterval(() => { if (!(document.activeElement as Element).matches("input, textarea")) tk.clock++; }, 60000);
    return () => clearInterval(t);
  });
  const moveCursor = (to: number | null) => { tk.cursor = to; tick().then(() => document.querySelector(".tk-row.cur")?.scrollIntoView({ block: "nearest" })); };
  function keys(e: KeyboardEvent) {
    const tg = e.target as HTMLElement;
    const typing = tg.matches("input, textarea, select");
    if (e.key === "Escape") {
      if (typing) { tg.blur(); return; }
      if (tk.selected) { tk.selected = null; return; }
      dsurfClosePage(api, true);
      return;
    }
    if (typing || e.ctrlKey || e.metaKey || e.altKey) return;
    const list = tk.view === "list" ? visible() : [];
    const i = list.findIndex((t) => t.id === tk.cursor);
    const t = list[i];
    const k = e.key.toLowerCase();
    if (k === "n") { e.preventDefault(); if (tk.view !== "list") tk.view = "list"; tick().then(() => document.getElementById("quick")?.focus()); }
    else if (e.key === "/") { e.preventDefault(); document.getElementById("search")?.focus(); }
    else if (k === "j" || e.key === "ArrowDown") { e.preventDefault(); moveCursor((list[Math.min(list.length - 1, i + 1)] || {}).id ?? null); }
    else if (k === "k" || e.key === "ArrowUp") { e.preventDefault(); moveCursor((list[Math.max(0, i - 1)] || {}).id ?? null); }
    else if ((k === "x" || e.key === " ") && t) { e.preventDefault(); toggle(t); }
    else if (e.key === "Enter" && t) tk.selected = t.id;
    else if ((e.key === "Delete" || e.key === "Backspace") && t) { api("task_delete", { id: t.id }); toast("Task deleted"); }
    else if (["0", "1", "2", "3"].includes(e.key) && t) update(t, { priority: Number(e.key) });
    else if (k === "w") setView("week");
    else if (k === "l") setView("list");
  }
</script>

<svelte:document onkeydown={keys} />

<div class="grain"></div>
<header class="bar">
  <span class="logo"><Icon name="check-square" /></span><span class="title">Tasks</span>
  <span class="grow"></span>
  <div class="seg" id="views" role="group" aria-label="View">
    <button data-v="list" title="List (L)" aria-pressed={!!tk.H && tk.view === "list"} onclick={() => setView("list")}><Icon name="list" cls="sm" /> List</button>
    <button data-v="week" title="Week (W)" aria-pressed={!!tk.H && tk.view === "week"} onclick={() => setView("week")}><Icon name="calendar-blank" cls="sm" /> Week</button>
  </div>
  <button class="icon-btn" id="density" class:on={tk.compact} title="Compact rows" aria-label="Compact rows" onclick={() => { tk.compact = !tk.compact; persist(); }}><Icon name="rows" /></button>
  <button class="icon-btn" id="close" title="Close (Esc)" aria-label="Close" onclick={() => dsurfClosePage(api)}><Icon name="x" /></button>
</header>
<div class="lib tk">
  <nav class="lib-tabs tk-nav" id="nav" aria-label="Task lists">{#if tk.H}<Nav />{/if}</nav>
  <div class="lib-main tk-main" id="main">
    {#key tk.switched}
      <div class="inner" class:anim-rise={tk.switched > 0} id="inner">{#if tk.H}{#if tk.view === "week"}<WeekView />{:else}<ListView />{/if}{/if}</div>
    {/key}
  </div>
  <aside class="tk-detail" id="detail" hidden={!sel} aria-label="Task details">{#if sel}{#key sel.id}<Detail t={sel} />{/key}{/if}</aside>
</div>
{#if tk.menu}
  <div class="menu-pop" style:top="{tk.menu.top}px" style:left="{tk.menu.left}px">
    {#each tk.menu.items as [label, fn] (label)}<button onclick={() => { tk.menu = null; fn(); }}>{label}</button>{/each}
  </div>
{/if}
<div id="toast" hidden={!tk.toast} role="status">{#if tk.toast}<Icon name="check-circle" cls="sm" /><span>{tk.toast}</span>{/if}</div>
