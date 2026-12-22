<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import Fav from "./Fav.svelte";
  import { api } from "../lib/bridge";
  import { enter } from "./anim";
  import { label, renameTab, sd, tabMenu, type Json } from "./state.svelte";

  let { tab, section, filtered = false }: { tab: Json; section: string; filtered?: boolean } = $props();
  const S = $derived(sd.S);
  let tip = $state("");
  let dragging = $state(false);
  let drop = $state<"" | "before" | "into">("");

  // Tooltip filled on hover: the blocked count changes many times a load.
  function hover() {
    const t = (S.essentials || []).concat(...S.workspaces.map((w: Json) => (w.tabs || []).concat(w.pinned || [], ...(w.folders || []).map((f: Json) => f.tabs || []))))
      .find((x: Json) => x && x.id === tab.id) || tab;
    tip = `${label(t)}\n${t.url}` + (t.blocked ? `\n${t.blocked} requests blocked` : "") +
      (t.mem && (t.lifecycle === "active" || t.lifecycle === "hidden") ? `\n${t.mem} MB memory` : "") +
      (t.lifecycle === "frozen" ? "\nPaused: memory freed, wakes instantly"
        : t.lifecycle === "discarded" ? "\nAsleep: unloaded, reloads when opened" : "");
  }
  function click(e: MouseEvent) {
    if ((e.ctrlKey || e.metaKey) && S.active && S.active !== tab.id) api("split", { tabs: [S.active, tab.id] });
    else sd.choose(tab.id);
  }
  // Upper third: drop before this tab (reorder). Middle: group with it.
  function into(e: DragEvent, el: HTMLElement) {
    if (section === "pinned" || section === "essential") return false;
    const r = el.getBoundingClientRect();
    return e.clientY > r.top + r.height / 3;
  }
  function dropped(e: DragEvent) {
    e.preventDefault();
    const g = drop === "into";
    drop = "";
    const id = Number(e.dataTransfer!.getData("text/dsurf-tab"));
    if (!id || id === tab.id) return;
    if (g) { api("group_tabs", { tab: tab.id, other: id }); return; }
    const row = e.currentTarget as HTMLElement;
    const list = [...row.parentElement!.children].filter((n) => (n as HTMLElement).dataset.id && !n.classList.contains("leave")).map((n) => Number((n as HTMLElement).dataset.id));
    let index = list.indexOf(tab.id);
    const from = list.indexOf(id);
    if (from !== -1 && from < index) index -= 1;
    api("move_tab", { tab: id, index });
  }
  function dragEnd(e: DragEvent) {
    dragging = false;
    // Dropped outside the sidebar, on a page: split with it. Pages also
    // see the drop, but not on every platform.
    if (e.dataTransfer!.dropEffect === "none" && (e.screenX || e.screenY) &&
        (e.clientX < 0 || e.clientY < 0 || e.clientX > innerWidth || e.clientY > innerHeight)) {
      api("drop_tab_at", { tab: tab.id, x: e.screenX, y: e.screenY });
    }
  }
</script>

<div class="tab" class:active={tab.id === S.active} class:split={S.split.includes(tab.id)} class:asleep={tab.lifecycle === "discarded"} class:frozen={tab.lifecycle === "frozen"}
  class:loading={!!tab.loading} class:dragging class:drop-before={drop === "before"} class:drop-into={drop === "into"} class:filtered
  role="button" tabindex="0" data-id={tab.id} data-section={section} title={tip || undefined} draggable="true"
  in:enter|global={section}
  onmouseenter={hover} onclick={click} ondblclick={(e) => { e.preventDefault(); renameTab(tab); }}
  onauxclick={(e) => { if (e.button === 1) api("close_tab", { tab: tab.id }); }}
  oncontextmenu={(e) => { e.preventDefault(); tabMenu(tab, section, e.clientX, e.clientY); }}
  onkeydown={(e) => { if (e.key === "Enter") (e.currentTarget as HTMLElement).click(); }}
  ondragstart={(e) => {
    e.dataTransfer!.setData("text/dsurf-tab", String(tab.id));
    // Dropped on the page, this splits the view (the engine reads it).
    e.dataTransfer!.setData("text/plain", `dsurf-tab:${tab.id}`);
    e.dataTransfer!.effectAllowed = "copyMove";
    dragging = true;
  }}
  ondragend={dragEnd}
  ondragover={(e) => { e.preventDefault(); drop = into(e, e.currentTarget as HTMLElement) ? "into" : "before"; }}
  ondragleave={() => (drop = "")} ondrop={dropped}
><Fav {tab} /><span class="title" class:renamed={!!tab.renamed}>{label(tab)}</span>{#if tab.call}<span class="incall" title="In a call, or using your microphone or camera" role="img" aria-label="In a call"><Icon name="phone-call" cls="sm" /></span>{/if}{#if tab.playing || tab.muted}<button class="audio" title={tab.muted ? "Unmute" : "Mute"} aria-label={tab.muted ? "Unmute" : "Mute"} onclick={(e) => { e.stopPropagation(); api("media_mute", { tab: tab.id }); }}><Icon name={tab.muted ? "speaker-slash" : "speaker-high"} cls="sm" /></button>{/if}<button class="close" title={section === "pinned" ? "Close (stays pinned)" : "Close tab"} aria-label={section === "pinned" ? "Close (stays pinned)" : "Close tab"} onclick={(e) => { e.stopPropagation(); api("close_tab", { tab: tab.id }); }}><Icon name={section === "pinned" ? "minus" : "x"} cls="sm" /></button></div>
