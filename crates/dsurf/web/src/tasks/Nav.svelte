<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import { api } from "../lib/bridge";
  import { SMART, allLists, persist, popMenu, tk, update } from "./state.svelte";

  type Item = { id: string; name: string; icon: string; count: number; color?: string; list?: { name: string; color: string } };
  const LIST_COLORS = ["#7c83ff", "#3fc48f", "#f4b544", "#f2706b", "#4fb6e8", "#c77dff", "#9aa0a6"];
  const smart = $derived<Item[]>(SMART.map(([id, name, icon, f]) => ({ id, name, icon, count: id === "done" ? 0 : tk.tasks.filter(f).length })));
  const lists = $derived<Item[]>([
    { id: "list:", name: "Inbox", icon: "tray-arrow-down", count: tk.tasks.filter((t) => !t.done && !t.list).length },
    ...allLists().map((l) => ({ id: "list:" + l.name, name: l.name, icon: "list-checks", count: tk.tasks.filter((t) => !t.done && t.list === l.name).length, color: l.color, list: l })),
  ]);
  const tags = $derived.by<Item[]>(() => {
    const n = new Map<string, number>();
    for (const t of tk.tasks) if (!t.done) for (const g of t.tags || []) n.set(g, (n.get(g) || 0) + 1);
    return [...n.entries()].sort((a, b) => b[1] - a[1]).slice(0, 20).map(([g, c]) => ({ id: "tag:" + g, name: "#" + g, icon: "hash", count: c }));
  });
  let drop = $state("");

  function pick(id: string) { tk.scope = id; tk.q = ""; tk.cursor = null; persist(); if (tk.view === "week") tk.view = "list"; tk.switched++; }
  function saveLists(lists: { name: string; color: string }[], extra = {}) { tk.H.lists = lists; api("task_lists_save", { lists, ...extra }); }
  function newList() {
    const name = prompt("List name");
    if (!name || !name.trim()) return;
    const ls = allLists().filter((l) => l.name !== name.trim());
    ls.push({ name: name.trim(), color: LIST_COLORS[ls.length % LIST_COLORS.length] });
    tk.scope = "list:" + name.trim();
    persist();
    saveLists(ls);
  }
  function listMenu(l: { name: string; color: string }, anchor: Element) {
    popMenu(anchor, [
      ["Rename…", () => {
        const to = prompt("Rename list", l.name);
        if (!to || !to.trim() || to.trim() === l.name) return;
        for (const t of tk.tasks) if (t.list === l.name) t.list = to.trim();
        if (tk.scope === "list:" + l.name) { tk.scope = "list:" + to.trim(); persist(); }
        saveLists(allLists().map((x) => (x.name === l.name ? { ...x, name: to.trim() } : x)), { rename_from: l.name, rename_to: to.trim() });
      }],
      ["Colour", () => {
        const i = LIST_COLORS.indexOf(l.color);
        saveLists(allLists().map((x) => (x.name === l.name ? { ...x, color: LIST_COLORS[(i + 1) % LIST_COLORS.length] } : x)));
      }],
      ["Delete list (tasks move to Inbox)", () => {
        if (!confirm(`Delete the list “${l.name}”? Its tasks move to the Inbox.`)) return;
        for (const t of tk.tasks) if (t.list === l.name) t.list = "";
        if (tk.scope === "list:" + l.name) { tk.scope = "list:"; persist(); }
        saveLists(allLists().filter((x) => x.name !== l.name), { rename_from: l.name, rename_to: "" });
      }],
    ]);
  }
  // Drop a task on a list or tag to move or tag it.
  function dropOn(it: Item) {
    const t = tk.tasks.find((x) => x.id === tk.dragging);
    if (!t) return;
    if (it.id.startsWith("list:")) update(t, { list: it.id.slice(5) });
    else if (!(t.tags || []).includes(it.id.slice(4))) update(t, { tags: [...(t.tags || []), it.id.slice(4)] });
  }
</script>

{#snippet item(it: Item)}
  {@const target = it.id.startsWith("list:") || it.id.startsWith("tag:")}
  <!-- svelte-ignore a11y_role_supports_aria_props_implicit (panels.css marks the open one by aria-selected) -->
  <button class="lib-tab" class:drop={drop === it.id} aria-current={tk.scope === it.id} aria-selected={tk.scope === it.id} onclick={() => pick(it.id)}
    ondragover={(e) => { if (target && tk.dragging) { e.preventDefault(); drop = it.id; } }}
    ondragleave={() => { if (drop === it.id) drop = ""; }}
    ondrop={(e) => { if (!target) return; e.preventDefault(); drop = ""; dropOn(it); }}
    oncontextmenu={(e) => { if (it.list) { e.preventDefault(); listMenu(it.list, e.currentTarget); } }}
  ><span class="tic" class:dotc={!!it.color} style:--c={it.color || undefined}><Icon name={it.icon} cls="sm" /></span><span class="nm">{it.name}</span><span class="n">{it.count ? String(it.count) : ""}</span></button>
{/snippet}

{#each smart as it (it.id)}{@render item(it)}{/each}
<div class="tk-sec">Lists</div>
{#each lists as it (it.id)}{@render item(it)}{/each}
<button class="btn ghost small tk-newlist" onclick={(e) => { e.stopPropagation(); newList(); }}><Icon name="plus" cls="sm" />New list</button>
{#if tags.length}
  <div class="tk-sec">Tags</div>
  {#each tags as it (it.id)}{@render item(it)}{/each}
{/if}
<span class="grow"></span>
<div class="lib-foot"><span>Keys: N new · / search · J/K move · X done · Enter details</span></div>
