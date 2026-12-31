<script lang="ts">
  // Draw on a screenshot: cut out a part, arrows, boxes, and blur (made of
  // big blocks from the picture's own average colours, so it cannot be undone).
  import Icon from "../lib/Icon.svelte";
  import { api, ask } from "../lib/bridge";
  import { page } from "./state.svelte";

  type Tool = "crop" | "arrow" | "box" | "blur";
  type Pt = { x: number; y: number };
  type Op = { tool: Tool; a: Pt; b: Pt; color: string };
  const TOOLS: [Tool, string, string][] = [["arrow", "arrow-up-right", "Arrow"], ["box", "square", "Box"], ["blur", "drop", "Blur"], ["crop", "crop", "Cut out"]];
  const COLORS = ["#e5484d", "#ffb224", "#30a46c", "#0091ff", "#111111", "#ffffff"];
  const NAMES = ["Red", "Yellow", "Green", "Blue", "Black", "White"];

  let canvas: HTMLCanvasElement | undefined = $state();
  let img = $state.raw<HTMLImageElement | null>(null);
  let ops = $state.raw<Op[]>([]);
  let undone = $state.raw<Op[]>([]);
  let now = $state.raw<Op | null>(null);
  let tool = $state<Tool>("arrow");
  let color = $state(COLORS[0]);

  $effect(() => {
    const s = page.shot;
    if (!s) return;
    const i = new Image();
    i.onload = () => { img = i; ops = []; undone = []; };
    i.src = "data:image/png;base64," + s.data;
  });

  const rect = (o: Op) => ({ x: Math.min(o.a.x, o.b.x), y: Math.min(o.a.y, o.b.y), w: Math.abs(o.a.x - o.b.x), h: Math.abs(o.a.y - o.b.y) });
  /** The part of the picture that shows: the last cut. */
  const view = $derived.by(() => {
    if (!img) return { x: 0, y: 0, w: 1, h: 1 };
    const c = ops.filter((o) => o.tool === "crop").pop();
    return c ? rect(c) : { x: 0, y: 0, w: img.naturalWidth, h: img.naturalHeight };
  });

  function paint(g: CanvasRenderingContext2D, o: Op) {
    const r = rect(o), px = Math.max(3, img!.naturalWidth / 400);
    if (o.tool === "blur") {
      if (r.w < 2 || r.h < 2) return;
      const step = Math.max(12, Math.round(img!.naturalWidth / 90));
      const cols = Math.max(1, Math.round(r.w / step)), rows = Math.max(1, Math.round(r.h / step));
      const small = new OffscreenCanvas(cols, rows), s = small.getContext("2d")!;
      s.imageSmoothingQuality = "high";
      s.drawImage(img!, r.x, r.y, r.w, r.h, 0, 0, cols, rows);
      g.imageSmoothingEnabled = false;
      g.drawImage(small, 0, 0, cols, rows, r.x, r.y, r.w, r.h);
      g.imageSmoothingEnabled = true;
      return;
    }
    g.strokeStyle = g.fillStyle = o.color; g.lineWidth = px; g.lineCap = g.lineJoin = "round";
    if (o.tool === "box") g.strokeRect(r.x, r.y, r.w, r.h);
    if (o.tool === "arrow") {
      const t = Math.atan2(o.b.y - o.a.y, o.b.x - o.a.x), h = px * 5;
      g.beginPath(); g.moveTo(o.a.x, o.a.y); g.lineTo(o.b.x - Math.cos(t) * h * .7, o.b.y - Math.sin(t) * h * .7); g.stroke();
      g.beginPath(); g.moveTo(o.b.x, o.b.y);
      for (const d of [.45, -.45]) g.lineTo(o.b.x - Math.cos(t + d) * h, o.b.y - Math.sin(t + d) * h);
      g.closePath(); g.fill();
    }
  }
  function draw(c: HTMLCanvasElement, live: Op | null) {
    c.width = Math.max(1, Math.round(view.w)); c.height = Math.max(1, Math.round(view.h));
    const g = c.getContext("2d")!;
    g.translate(-view.x, -view.y);
    g.drawImage(img!, 0, 0);
    // Blur first: arrows and boxes stay sharp on top of it.
    const list = live ? [...ops, live] : ops;
    for (const o of list) if (o.tool === "blur") paint(g, o);
    for (const o of list) if (o.tool === "arrow" || o.tool === "box") paint(g, o);
    if (live?.tool === "crop") {
      const r = rect(live);
      g.fillStyle = "rgba(0,0,0,.5)"; g.beginPath(); g.rect(view.x, view.y, view.w, view.h); g.rect(r.x, r.y, r.w, r.h); g.fill("evenodd");
    }
  }
  $effect(() => { if (img && canvas) draw(canvas, now); });

  function at(e: PointerEvent): Pt {
    const b = canvas!.getBoundingClientRect(), k = view.w / b.width;
    const clamp = (v: number, n: number) => Math.min(Math.max(v, 0), n);
    return { x: view.x + clamp((e.clientX - b.left) * k, view.w), y: view.y + clamp((e.clientY - b.top) * k, view.h) };
  }
  function down(e: PointerEvent) { if (e.button) return; canvas!.setPointerCapture(e.pointerId); const p = at(e); now = { tool, a: p, b: p, color }; }
  function move(e: PointerEvent) { if (now) now = { ...now, b: at(e) }; }
  function up() {
    if (now && Math.hypot(now.a.x - now.b.x, now.a.y - now.b.y) > 6) { ops = [...ops, now]; undone = []; }
    now = null;
  }
  function undo() { if (ops.length) { undone = [...undone, ops[ops.length - 1]]; ops = ops.slice(0, -1); } }
  function redo() { if (undone.length) { ops = [...ops, undone[undone.length - 1]]; undone = undone.slice(0, -1); } }

  const blob = () => new Promise<Blob>((ok, no) => { const c = document.createElement("canvas"); draw(c, null); c.toBlob((b) => (b ? ok(b) : no(new Error("no picture"))), "image/png"); });
  async function copy() {
    try { await navigator.clipboard.write([new ClipboardItem({ "image/png": blob() })]); api("shot_copied"); page.toast = ""; } catch { (window.dsurf!.toast as (t: string) => void)("Could not copy the picture. Save it instead."); }
  }
  async function save() {
    const b = new Uint8Array(await (await blob()).arrayBuffer());
    let s = "";
    for (let i = 0; i < b.length; i += 32768) s += String.fromCharCode(...b.subarray(i, i + 32768));
    await ask("shot_save", { title: page.shot.title, data: btoa(s) });
  }
  function key(e: KeyboardEvent) {
    if (!(e.ctrlKey || e.metaKey)) return;
    const k = e.key.toLowerCase();
    if (k === "z") { e.preventDefault(); if (e.shiftKey) redo(); else undo(); } else if (k === "y") { e.preventDefault(); redo(); } else if (k === "c") { e.preventDefault(); copy(); } else if (k === "s") { e.preventDefault(); save(); }
  }
</script>

<svelte:window onkeydown={key} />
<div class="bar" role="toolbar" aria-label="Drawing tools">
  {#each TOOLS as [id, ic, name] (id)}<button class="btn" aria-pressed={tool === id} onclick={() => (tool = id)}><Icon name={ic} cls="sm" />{name}</button>{/each}
  <span class="sep"></span>
  {#each COLORS as c, i (c)}<button class="dot" style:background={c} aria-label={NAMES[i]} title={NAMES[i]} aria-pressed={color === c} onclick={() => (color = c)}></button>{/each}
  <span class="sep"></span>
  <button class="btn" disabled={!ops.length} title="Undo (Ctrl+Z)" aria-label="Undo" onclick={undo}><Icon name="arrow-counter-clockwise" cls="sm" /></button>
  <button class="btn" disabled={!undone.length} title="Redo (Ctrl+Y)" aria-label="Redo" onclick={redo}><Icon name="arrow-clockwise" cls="sm" /></button>
  <span class="grow"></span>
  <button class="btn" onclick={copy} disabled={!img}><Icon name="copy" cls="sm" />Copy</button>
  <button class="btn primary" onclick={save} disabled={!img}><Icon name="download-simple" cls="sm" />Save</button>
</div>
<div class="stage"><canvas bind:this={canvas} aria-label="Screenshot" onpointerdown={down} onpointermove={move} onpointerup={up} onpointercancel={() => (now = null)}></canvas></div>
{#if page.toast}<div class="toast" role="status">{page.toast}</div>{/if}

<style>
  :global(body) { display: flex; flex-direction: column; height: 100vh; margin: 0; }
  .bar { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; padding: 10px 14px; border-bottom: 1px solid var(--border); }
  .bar .btn[aria-pressed="true"] { background: var(--active); }
  .sep { width: 1px; height: 20px; background: var(--border); margin: 0 6px; } .grow { flex: 1; }
  .dot { width: 20px; height: 20px; border-radius: 50%; border: 2px solid var(--border-strong); padding: 0; cursor: pointer; }
  .dot[aria-pressed="true"] { outline: 2px solid var(--text); outline-offset: 2px; }
  .stage { flex: 1; min-height: 0; display: grid; place-items: center; padding: 20px; }
  canvas { max-width: 100%; max-height: 100%; min-height: 0; border-radius: 6px; box-shadow: 0 0 0 1px var(--border), 0 8px 30px rgba(0, 0, 0, .25); cursor: crosshair; touch-action: none; }
</style>
