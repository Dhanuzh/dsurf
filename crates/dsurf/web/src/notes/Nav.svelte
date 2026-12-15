<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import { api } from "../lib/bridge";
  import { inScope, nt, openNew, persist, popMenu, setScope } from "./state.svelte";

  type Item = { id: string; name: string; icon: string; count: number; depth?: number };
  const fixed = $derived<Item[]>([
    { id: "all", name: "All notes", icon: "notepad", count: nt.notes.length },
    { id: "fav", name: "Favourites", icon: "star", count: nt.notes.filter((n) => n.favorite).length },
    { id: "recent", name: "Last 7 days", icon: "clock-counter-clockwise", count: nt.notes.filter((n) => inScope(n, "recent")).length },
    { id: "tasks", name: "With open to-dos", icon: "check-square", count: nt.notes.filter((n) => n.open_tasks > 0).length },
  ]);
  const folders = $derived<Item[]>(((nt.H && nt.H.folders) || []).map((f: string) => ({ id: "folder:" + f, name: f.split("/").pop()!, icon: "folder-simple", count: nt.notes.filter((n) => inScope(n, "folder:" + f)).length, depth: f.split("/").length - 1 })));
  const tags = $derived.by<Item[]>(() => {
    const m = new Map<string, number>();
    for (const n of nt.notes) for (const t of n.tags || []) m.set(t, (m.get(t) || 0) + 1);
    return [...m.entries()].sort((a, b) => b[1] - a[1]).slice(0, 30).map(([t, c]) => ({ id: "tag:" + t, name: "#" + t, icon: "hash", count: c }));
  });
  let drop = $state("");

  function newFolder() {
    const parent = nt.scope.startsWith("folder:") ? nt.scope.slice(7) : "";
    const name = prompt(parent ? `New folder in ${parent}` : "New folder");
    if (!name || !name.trim()) return;
    const f = (parent ? parent + "/" : "") + name.trim();
    api("note_folder_new", { folder: f });
    setScope("folder:" + f);
  }
  function folderMenu(f: string, anchor: Element) {
    popMenu(anchor, [
      ["New note here", () => openNew(f)],
      ["New folder inside…", () => { const n = prompt(`New folder in ${f}`); if (n && n.trim()) api("note_folder_new", { folder: f + "/" + n.trim() }); }],
      ["Rename…", () => {
        const to = prompt("Rename folder", f.split("/").pop());
        if (!to || !to.trim()) return;
        const parent = f.includes("/") ? f.slice(0, f.lastIndexOf("/") + 1) : "";
        api("note_folder_rename", { from: f, to: parent + to.trim() });
        if (nt.scope === "folder:" + f) { nt.scope = "folder:" + parent + to.trim(); persist(); }
      }],
      ["Delete (only if empty)", () => api("note_folder_delete", { folder: f })],
    ]);
  }
</script>

{#snippet item(it: Item)}
  {@const target = it.id === "all" || it.id.startsWith("folder:")}
  <!-- svelte-ignore a11y_role_supports_aria_props_implicit (panels.css marks the open one by aria-selected) -->
  <button class="lib-tab" class:drop={drop === it.id} aria-current={nt.scope === it.id} aria-selected={nt.scope === it.id} style:padding-left={it.depth ? `${10 + it.depth * 14}px` : undefined}
    onclick={() => setScope(it.id)}
    ondragover={(e) => { if (target && nt.dragging) { e.preventDefault(); drop = it.id; } }}
    ondragleave={() => { if (drop === it.id) drop = ""; }}
    ondrop={(e) => { if (!target) return; e.preventDefault(); drop = ""; if (nt.dragging) api("note_move", { name: nt.dragging, folder: it.id === "all" ? "" : it.id.slice(7) }); }}
    oncontextmenu={(e) => { if (it.id.startsWith("folder:")) { e.preventDefault(); folderMenu(it.id.slice(7), e.currentTarget); } }}
  ><span class="tic"><Icon name={it.icon} cls="sm" /></span><span class="nm">{it.name}</span><span class="n">{it.count ? String(it.count) : ""}</span></button>
{/snippet}

{#each fixed as it (it.id)}{@render item(it)}{/each}
<div class="tk-sec">Folders</div>
{#each folders as it (it.id)}{@render item(it)}{/each}
<button class="btn ghost small tk-newlist" onclick={(e) => { e.stopPropagation(); newFolder(); }}><Icon name="plus" cls="sm" />New folder</button>
{#if tags.length}
  <div class="tk-sec">Tags</div>
  {#each tags as it (it.id)}{@render item(it)}{/each}
{/if}
<span class="grow"></span>
<div class="lib-foot">
  <button class="btn ghost small" onclick={(e) => { e.stopPropagation(); api("notes_folder"); }}><Icon name="folder-open" cls="sm" />Open notes folder</button>
  <span>Plain Markdown files: any editor can open them.</span>
</div>
