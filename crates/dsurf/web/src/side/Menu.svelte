<script lang="ts">
  // The sidebar's menus. A submenu opens beside its item; when the view is
  // too narrow for that, it replaces the menu's items (with a Back row).
  import { tick, untrack } from "svelte";
  import Icon from "../lib/Icon.svelte";
  import Glyph from "./Glyph.svelte";
  import Fav from "./Fav.svelte";
  import { api } from "../lib/bridge";
  import { hideMenu, sd, type MenuItem } from "./state.svelte";

  let { menu }: { menu: { items: MenuItem[]; x: number; y: number; n: number } } = $props();
  let box: HTMLDivElement;
  let subBox = $state<HTMLDivElement>();
  let items = $state.raw<MenuItem[]>([]);
  let stack: MenuItem[][] = [];
  let sub = $state.raw<{ items: MenuItem[]; at: number; anchor: HTMLElement } | null>(null);
  let pos = $state({ left: 0, top: 0, origin: "top left" });
  let subPos = $state({ left: 0, top: 0 });

  $effect(() => {
    // A new menu: measure it, place it inside the view, focus its first item.
    const m = menu;
    untrack(() => {
      items = m.items;
      stack = [];
      sub = null;
      tick().then(() => {
        box.style.animation = "none";
        void box.offsetWidth;
        box.style.animation = "";
        const r = box.getBoundingClientRect();
        const left = Math.min(m.x, innerWidth - r.width - 6);
        const top = m.y + r.height > innerHeight - 6 ? Math.max(6, m.y - r.height) : m.y;
        pos = { left: Math.max(6, left), top: Math.max(6, top), origin: top < m.y ? "bottom left" : "top left" };
        (box.querySelector(".mi") as HTMLElement | null)?.focus();
      });
    });
  });

  const wide = () => box.getBoundingClientRect().right + 190 <= innerWidth - 4;
  async function openSub(anchor: HTMLElement, list: MenuItem[], at: number) {
    sub = null;
    if (!wide()) {
      stack.push(items);
      items = [["Back", () => { const prev = stack.pop(); if (prev) { items = prev; tick().then(() => (box.querySelector(".mi") as HTMLElement | null)?.focus()); } }, "caret-left", { keep: true }], "-", ...list];
      await tick();
      (box.querySelector(".mi") as HTMLElement | null)?.focus();
      return;
    }
    sub = { items: list, at, anchor };
    await tick();
    const r = anchor.getBoundingClientRect();
    const w = subBox!.getBoundingClientRect();
    let left = r.right + 4;
    if (left + w.width > innerWidth - 4) left = Math.max(4, r.left - w.width - 4);
    subPos = { left, top: Math.max(6, Math.min(r.top - 5, innerHeight - w.height - 6)) };
  }
  function run(it: MenuItem) {
    if (!Array.isArray(it)) return;
    const [, fn, , o = {}] = it;
    if (!o.keep) hideMenu();
    fn?.();
  }
  function cycle(e: KeyboardEvent, root: HTMLElement) {
    const list = [...root.querySelectorAll(".mi")] as HTMLElement[];
    const i = list.indexOf(document.activeElement as HTMLElement);
    if (e.key === "ArrowDown") { e.preventDefault(); list[(i + 1) % list.length]?.focus(); }
    if (e.key === "ArrowUp") { e.preventDefault(); list[(i - 1 + list.length) % list.length]?.focus(); }
  }
  const zoomPct = $derived(Math.round(Math.pow(1.2, sd.S && sd.S.nav ? sd.S.nav.zoom || 0 : 0) * 100));
</script>

{#snippet list(its: MenuItem[], nested: boolean)}
  {#each its as it, i (i)}
    {#if it === "-"}<div class="msep"></div>
    {:else if "head" in it}<div class="mhead">{it.head}</div>
    {:else if "zoom" in it}
      <div class="mzoom"><span class="lbl">Zoom</span><button title="Zoom out (Ctrl+-)" onclick={(e) => { e.stopPropagation(); api("zoom_out"); }}><Icon name="minus" cls="sm" /></button><span class="pct" title="Reset zoom (Ctrl+0)" role="button" tabindex="-1" onclick={() => api("zoom_reset")} onkeydown={() => {}}>{zoomPct}%</span><button title="Zoom in (Ctrl+=)" onclick={(e) => { e.stopPropagation(); api("zoom_in"); }}><Icon name="plus" cls="sm" /></button></div>
    {:else}
      {@const [txt, , ic, o = {}] = it}
      <button class="mi" class:danger={!!o.danger} class:open={!nested && sub?.at === i} role="menuitem" disabled={!!o.disabled}
        onclick={(e) => { if (o.sub) openSub(e.currentTarget, o.sub, i); else run(it); }}
        onmouseenter={(e) => { if (o.sub) { if (!nested && wide()) openSub(e.currentTarget, o.sub, i); } else if (!nested) sub = null; }}
        onkeydown={(e) => { if (o.sub && e.key === "ArrowRight") { e.preventDefault(); openSub(e.currentTarget, o.sub, i).then(() => (subBox?.querySelector(".mi") as HTMLElement | null)?.focus()); } }}
      >{#if o.img !== undefined}{#if o.img}<img class="mimg" src={o.img} alt="" />{:else}<Icon name="puzzle-piece" cls="sm" />{/if}{:else if o.tab}<Fav tab={o.tab} />{:else if o.glyph}<Glyph v={o.glyph} cls="sm" />{:else if ic}<Icon name={ic} cls="sm" />{:else}<span class="glyph"></span>{/if}<span class="lbl">{txt}</span>{#if o.check}<Icon name="check" cls="sm chk" />{/if}{#if o.kbd}<span class="kbd">{o.kbd}</span>{/if}{#if o.sub}<span class="sub-caret"><Icon name="caret-right" cls="xs" /></span>{/if}</button>
    {/if}
  {/each}
{/snippet}

<div id="menu" role="menu" tabindex="-1" bind:this={box} style:left="{pos.left}px" style:top="{pos.top}px" style:transform-origin={pos.origin} onkeydown={(e) => cycle(e, box)}>{@render list(items, false)}</div>
{#if sub}
  {@const anchor = sub.anchor}
  <div id="submenu" role="menu" tabindex="-1" bind:this={subBox} style:left="{subPos.left}px" style:top="{subPos.top}px"
    onkeydown={(e) => { cycle(e, subBox!); if (e.key === "ArrowLeft" || e.key === "Escape") { e.preventDefault(); sub = null; anchor.focus(); } }}>{@render list(sub.items, true)}</div>
{/if}
