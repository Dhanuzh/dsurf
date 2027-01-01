<script lang="ts">
  import Card from "./Card.svelte";
  import Favicon from "./Favicon.svelte";
  import Icon from "../lib/Icon.svelte";
  import { api } from "../lib/bridge";
  import { aiOn } from "../lib/ai";
  import { host } from "../lib/util";
  import { st, type Json } from "./state.svelte";

  const refresh = () => setTimeout(() => api("start_ready"), 150);
  const go = (url: string) => api("start_go", { text: url });
  const D = $derived(st.D);
  const now = $derived(Math.floor(st.now.getTime() / 1000));
  const end = $derived(Math.floor(new Date(new Date(st.now).setHours(23, 59, 59)).getTime() / 1000));
  const shown = $derived(st.layout.order.filter((k) => !st.layout.hidden.includes(k)));
  // As many columns as list widgets, so a hidden one leaves no gap.
  const cols = $derived(String(Math.max(1, shown.filter((k) => k !== "focus").length)));
  const today = $derived(D.tasks.filter((t: Json) => t.due && t.due <= end).sort((a: Json, b: Json) => a.due - b.due));

  let task = $state("");
  let note = $state("");
  let done = $state<Record<string, boolean>>({});
  $effect(() => { void st.D; done = {}; });
  $effect(() => { if (st.lostNote) note = st.lostNote.text; });
  function addTask(e: SubmitEvent) {
    e.preventDefault();
    if (!task.trim()) return;
    const r = dsurfWhen.parse(task);
    api("task_add", { text: r.text, due: r.due || Math.floor(new Date(new Date().setHours(18, 0, 0, 0)).getTime() / 1000) });
    task = "";
    refresh();
  }
  function addNote(e: SubmitEvent) {
    e.preventDefault();
    const text = note.trim();
    if (!text) return;
    api("note_save", { name: "Untitled", text: text + "\n", key: "start" });
    note = "";
    refresh();
  }
</script>

<div class="widgets" id="widgets" style:--wcols={cols}>
  {#each shown as k (k)}
    {#if k === "today"}
      <Card key="today" icon="check-square" title="Today" action={["All tasks", () => api("open_tasks")]}>
        <form class="start-add" onsubmit={addTask}>
          <input class="input" placeholder="Add a task… e.g. send report at 4pm" aria-label="Add a task" bind:value={task} />
        </form>
        {#if !today.length}<div class="empty">Nothing due today.</div>{/if}
        {#each today.slice(0, 6) as t (t.id)}
          <label class="stask" class:late={t.due < now} class:done={done[t.id]}>
            <input aria-label={"Done: " + t.text} type="checkbox" onchange={() => { api("task_toggle", { id: t.id }); done[t.id] = true; }} />
            <span class="t">{t.text}</span><span class="d">{dsurfWhen.label(t.due)}</span>
          </label>
        {/each}
      </Card>
    {:else if k === "notes"}
      <Card key="notes" icon="note-pencil" title="Notes" action={["All notes", () => api("open_notes")]}>
        <form class="start-add" onsubmit={addNote}>
          <input class="input" placeholder="Quick note…" aria-label="Quick note" bind:value={note} />
        </form>
        {#if !(D.notes || []).length}<div class="empty">Notes you write stay on this computer.</div>{/if}
        {#each D.notes || [] as n (n.name)}
          <button class="srow" onclick={() => api("open_notes", { name: n.name })}>
            <Icon name="notepad" cls="sm" /><span class="srow-body"><span class="t">{n.name}</span><span class="sub">{n.preview || "Empty note"}</span></span>
          </button>
        {/each}
      </Card>
    {:else if k === "recent"}
      <Card key="recent" icon="clock-counter-clockwise" title="Recent" action={["History", () => api("show_history")]}>
        {#if !(D.recent || []).length}<div class="empty">Pages you visit show up here.</div>{/if}
        {#each D.recent || [] as v, i (i)}
          <button class="srow" title={v.url} onclick={() => go(v.url)}>
            <Favicon url={v.url} /><span class="srow-body"><span class="t">{v.title || host(v.url)}</span><span class="sub">{host(v.url)}</span></span>
          </button>
        {/each}
      </Card>
    {:else if k === "focus"}
      <Card key="focus" icon="timer" title="Focus">
        {#if D.focus.until > now}
          <div class="big-line">Until {new Date(D.focus.until * 1000).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" })}</div>
        {:else}
          <div class="focus-presets">
            {#each [25, 50] as m (m)}
              <button class="btn" onclick={() => { api("focus_start", { minutes: m, sites: D.focus.sites }); refresh(); }}>{m} min</button>
            {/each}
          </div>
        {/if}
        {#if D.time}<div class="muted">{Math.round(D.time / 60)} min on the web today</div>{/if}
        {#if aiOn(st.S)}
        <div class="sh sub-h">
          <Icon name="tree-structure" cls="sm" /><span>Work</span><span class="grow"></span>
          <button class="link-btn" onclick={() => api("open_work")}>New</button>
        </div>
        {#if !D.works.length}<div class="empty">Describe an outcome and helpers work on it.</div>{/if}
        {#each D.works as w (w.id)}
          <button class="swork" onclick={() => { api("open_work"); setTimeout(() => api("work_select", { work: w.id }), 200); }}>
            <span class="dot {w.status}"></span><span>{w.title}</span>
          </button>
        {/each}
        {/if}
      </Card>
    {/if}
  {/each}
</div>
