<script lang="ts">
  // dsurf's glass right-click menu for pages: Chromium's own items (Back,
  // Reload, Copy, Save image, Inspect…) and dsurf's, drawn here so it can be
  // glass. Picking sends the item's command back; Esc or clicking away closes.
  import { tick } from "svelte";
  import { api } from "../lib/bridge";
  import { menu, type Item } from "./state.svelte";

  let box: HTMLDivElement;
  const items = $derived(menu.stack.length ? menu.stack[menu.stack.length - 1].children || [] : menu.root);
  const pickable = (it: Item) => it.kind !== "separator" && it.enabled;

  function finish(cmd?: unknown, name?: string) {
    if (menu.done) return;
    menu.done = true;
    if (cmd === undefined) api("menu_close", { id: menu.id });
    else api("menu_pick", { id: menu.id, item: cmd, name: name || "" });
  }
  menu.finish = finish;
  menu.fit = fit;
  function choose(it: Item | undefined) {
    if (!it || !pickable(it)) return;
    if (it.kind === "submenu") {
      menu.stack = [...menu.stack, it];
      menu.sel = -1;
      fit();
      return;
    }
    finish(it.cmd, it.name);
  }
  function back() {
    menu.stack = menu.stack.slice(0, -1);
    menu.sel = -1;
    fit();
  }
  // Fit the window to what is drawn.
  async function fit() {
    await tick();
    const last = box.lastElementChild;
    const h = Math.ceil((last ? last.getBoundingClientRect().bottom + box.scrollTop : 0) + 10);
    if (Math.abs(h - innerHeight) > 1) api("menu_resize", { w: innerWidth, h });
  }
  function move(d: number) {
    const list = items;
    if (!list.some(pickable)) return;
    let i = menu.sel;
    do { i = (i + d + list.length) % list.length; } while (!pickable(list[i]));
    menu.sel = i;
  }
  // A letter: the next item whose label starts with it (& marks dropped).
  function jump(k: string) {
    const list = items;
    for (let d = 1; d <= list.length; d++) {
      const n = (menu.sel + d + list.length) % list.length;
      if (pickable(list[n]) && (list[n].label || "").replace(/&/g, "").trim().toLowerCase().startsWith(k)) { menu.sel = n; return; }
    }
  }
  function onkeydown(e: KeyboardEvent) {
    if (e.key === "ArrowDown") { e.preventDefault(); move(1); }
    else if (e.key === "ArrowUp") { e.preventDefault(); move(-1); }
    else if (e.key === "ArrowRight" && menu.sel >= 0 && items[menu.sel].kind === "submenu") choose(items[menu.sel]);
    else if (e.key === "ArrowLeft" && menu.stack.length) back();
    else if ((e.key === "Enter" || e.key === " ") && menu.sel >= 0) { e.preventDefault(); choose(items[menu.sel]); }
    // Esc in a submenu goes back one level, as in a native menu.
    else if (e.key === "Escape") { e.preventDefault(); if (menu.stack.length) back(); else finish(); }
    else if (e.key === "Tab") { e.preventDefault(); move(e.shiftKey ? -1 : 1); }
    else if (e.key === "Home" || e.key === "PageUp") { e.preventDefault(); menu.sel = -1; move(1); }
    else if (e.key === "End" || e.key === "PageDown") { e.preventDefault(); menu.sel = 0; move(-1); }
    else if (e.key.length === 1 && /\S/.test(e.key) && !e.ctrlKey && !e.altKey && !e.metaKey) jump(e.key.toLowerCase());
  }
</script>

<!-- Clicking away closes it (not the focus settling just after it opens). -->
<svelte:window onblur={() => { if (Date.now() - menu.opened > 400) finish(); }} />
<svelte:document {onkeydown} oncontextmenu={(e) => e.preventDefault()} />

<div id="m" role="menu" bind:this={box}>
  {#if menu.stack.length}
    <button class="mi back" onclick={back}><span class="tick">‹</span><span class="l">{menu.stack[menu.stack.length - 1].label}</span></button>
    <div class="sep"></div>
  {/if}
  {#each items as it, i (i)}
    {#if it.kind === "separator"}
      <div class="sep"></div>
    {:else}
      <button class="mi" class:sel={i === menu.sel} role="menuitem" disabled={!it.enabled}
        onmouseenter={() => (menu.sel = i)} onclick={() => choose(it)}><span class="tick">{it.checked ? "✓" : ""}</span><span class="l">{it.label}</span>{#if it.keys}<span class="k">{it.keys}</span>{/if}{#if it.kind === "submenu"}<span class="arrow">›</span>{/if}</button>
    {/if}
  {/each}
</div>
