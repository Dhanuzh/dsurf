<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import { inScope, nt, openNew, openNote } from "./state.svelte";

  function ago(secs: number) {
    const d = new Date(secs * 1000), now = new Date();
    if (d.toDateString() === now.toDateString()) return d.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });
    const days = Math.round((now.getTime() - d.getTime()) / 86400e3);
    if (days < 7) return d.toLocaleDateString(undefined, { weekday: "short" });
    return d.toLocaleDateString(undefined, { month: "short", day: "numeric" });
  }
  const list = $derived.by(() => {
    const ql = nt.q.toLowerCase().trim();
    const qt = ql.replace(/^#/, "");
    return nt.notes.filter((n) => inScope(n) && (!ql
      || n.title.toLowerCase().includes(ql)
      || (n.preview || "").toLowerCase().includes(ql)
      || n.folder.toLowerCase().includes(ql)
      || (n.tags || []).some((t: string) => qt === t || t.includes(qt))))
      .sort((a, b) => b.modified - a.modified);
  });
  const title = $derived(({ all: "All notes", fav: "Favourites", recent: "Last 7 days", tasks: "With open to-dos" } as Record<string, string>)[nt.scope]
    || (nt.scope.startsWith("folder:") ? nt.scope.slice(7).split("/").pop() : "#" + nt.scope.slice(4)));
</script>

<div class="nt-lhead"><h2>{title}</h2><span class="n">{list.length}</span></div>
{#if !list.length}
  <div class="tk-empty"><Icon name="notepad" cls="xl" /><div>{nt.q ? "No notes match." : "No notes here yet."}</div><button class="btn small" onclick={(e) => { e.stopPropagation(); openNew(); }}><Icon name="plus" cls="sm" />New note</button></div>
{/if}
{#each list as n (n.name)}
  <div class="nt-item" class:sel={nt.ed && nt.ed.old === n.name} tabindex="0" role="button" draggable="true"
    ondragstart={() => (nt.dragging = n.name)} ondragend={() => (nt.dragging = null)}
    onclick={() => openNote(n.name)} onkeydown={(e) => { if (e.key === "Enter") openNote(n.name); }}>
    <div class="nt-it"><span class="nt-t">{n.title}</span>{#if n.favorite}<span class="nt-star"><Icon name="star-fill" cls="sm" /></span>{/if}</div>
    <div class="nt-p">{n.preview || "Empty note"}</div>
    <div class="nt-im">
      <span>{ago(n.modified)}</span>
      {#if n.folder && !nt.scope.startsWith("folder:")}<span class="nt-f"><Icon name="folder-simple" cls="sm" />{n.folder}</span>{/if}
      {#if n.open_tasks}<span><Icon name="check-square" cls="sm" />{n.open_tasks}</span>{/if}
    </div>
    {#if (n.tags || []).length}<div class="nt-tags">{#each n.tags.slice(0, 4) as t (t)}<span class="tk-tag">#{t}</span>{/each}</div>{/if}
  </div>
{/each}
