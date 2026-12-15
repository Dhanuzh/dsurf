<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import { BGS, pickImage } from "./background";
  import { WIDGETS, resetLayout, saveBg, saveLayout, st } from "./state.svelte";

  const l = $derived(st.layout);
  const b = $derived(st.bg);
  const picTitle = $derived(b.image ? "Your picture (click to choose another)" : "Choose a picture");
  let dragging = $state<string | null>(null);
  let drop = $state<string | null>(null);

  function move(i: number, d: number) {
    const o = [...l.order];
    const j = i + d;
    if (j < 0 || j >= o.length) return;
    [o[i], o[j]] = [o[j], o[i]];
    saveLayout({ ...l, order: o });
  }
  function dropOn(e: DragEvent, k: string) {
    e.preventDefault();
    drop = null;
    const from = e.dataTransfer?.getData("text/plain");
    if (!from || from === k) return;
    const o = l.order.filter((x) => x !== from);
    o.splice(o.indexOf(k), 0, from);
    saveLayout({ ...l, order: o });
  }
</script>

<div class="start-custom" id="custom" hidden={!st.customOpen}>
  <div class="cust-h">Background</div>
  <div class="bg-swatches">
    {#each Object.entries(BGS) as [k, [name, css]] (k)}
      <button class="bg-sw" class:on={b.kind === k} title={name} aria-label={name} aria-pressed={b.kind === k}
        style:background={k === "sky" ? "url(sky-day.avif) center 30% / cover" : css || "var(--space-gradient), var(--bg)"}
        onclick={() => saveBg({ ...b, kind: k })}></button>
    {/each}
    <button class="bg-sw pic" class:on={b.kind === "image"} title={picTitle} aria-label={picTitle}
      style:background={b.image ? `url(${b.image}) center / cover` : null}
      onclick={() => (b.image && b.kind !== "image" ? saveBg({ ...b, kind: "image" }) : pickImage())}>
      {#if !b.image}<Icon name="image-square" cls="sm" />{/if}
    </button>
  </div>
  {#if b.kind === "image"}
    <label class="cust-row">
      <span>Dim</span>
      <input class="range" type="range" min="0" max="0.8" step="0.05" value={String(b.dim)} aria-label="Dim the picture"
        oninput={(e) => { const d = document.getElementById("start-dim"); if (d) d.style.opacity = e.currentTarget.value; }}
        onchange={(e) => saveBg({ ...st.bg, dim: Number(e.currentTarget.value) })} />
    </label>
    <button class="link-btn" onclick={pickImage}>Choose another picture</button>
    <button class="link-btn" onclick={() => saveBg({ kind: "space", dim: b.dim })}>Remove picture</button>
  {/if}
  <div class="cust-h sep">Start page</div>
  <div class="seg wide">
    {#each [["sky", "Calm"], ["dashboard", "Dashboard"]] as [v, name] (v)}
      <button aria-pressed={l.style === v} title={v === "sky" ? "The name, the time and the day's figures" : "Greeting, quick actions, frequent sites and widgets"}
        onclick={() => saveLayout({ ...l, style: v as "sky" | "dashboard" })}>{name}</button>
    {/each}
  </div>
  {#if l.style === "dashboard"}
    <label class="cust-row">
      <input type="checkbox" checked={l.tiles} onchange={(e) => saveLayout({ ...l, tiles: e.currentTarget.checked })} />
      <span class="grow">Frequent sites</span>
    </label>
    {#each l.order as k, i (k)}
      <!-- Drag the handle to reorder (the arrows do the same from the keyboard). -->
      <div class="cust-row" class:dragging={dragging === k} class:drop={drop === k} draggable="true" role="listitem"
        ondragstart={(e) => { e.dataTransfer?.setData("text/plain", k); dragging = k; }}
        ondragend={() => (dragging = null)}
        ondragover={(e) => { e.preventDefault(); drop = k; }}
        ondragleave={() => (drop = null)}
        ondrop={(e) => dropOn(e, k)}>
        <span class="grip"><Icon name="dots-six-vertical" cls="sm" /></span>
        <label class="grow">
          <input type="checkbox" checked={!l.hidden.includes(k)}
            onchange={(e) => saveLayout({ ...l, hidden: e.currentTarget.checked ? l.hidden.filter((h) => h !== k) : [...l.hidden, k] })} />
          <span>{WIDGETS[k]}</span>
        </label>
        <button class="icon-btn sm" title="Move {WIDGETS[k]} up" aria-label="Move {WIDGETS[k]} up" disabled={i === 0} onclick={() => move(i, -1)}><Icon name="caret-up" cls="sm" /></button>
        <button class="icon-btn sm" title="Move {WIDGETS[k]} down" aria-label="Move {WIDGETS[k]} down" disabled={i === l.order.length - 1} onclick={() => move(i, 1)}><Icon name="caret-down" cls="sm" /></button>
      </div>
    {/each}
  {/if}
  <button class="link-btn" onclick={resetLayout}>Reset layout</button>
</div>
