<script lang="ts">
  // Space theme, Zen-style: up to three colour dots on a wheel (angle = hue,
  // distance = vividness), a harmony that derives the other dots from the
  // first, opacity, grain texture and light/dark mode. Saved per space.
  import Icon from "../lib/Icon.svelte";
  import Glyph from "./Glyph.svelte";
  import { api } from "../lib/bridge";
  import { resetTheme, sd, type Json } from "./state.svelte";

  const ALGOS = [["floating", "Free"], ["complementary", "Complementary"], ["split", "Split"], ["analogous", "Analogous"], ["triadic", "Triadic"]];
  const PRESETS = [
    { dots: [{ a: 255, d: 0.75 }], algo: "floating" },
    { dots: [{ a: 350, d: 0.7 }], algo: "floating" },
    { dots: [{ a: 150, d: 0.65 }], algo: "floating" },
    { dots: [{ a: 30, d: 0.8 }], algo: "floating" },
    { dots: [{ a: 200, d: 0.8 }], algo: "analogous" },
    { dots: [{ a: 280, d: 0.7 }], algo: "complementary" },
    { dots: [{ a: 10, d: 0.85 }, { a: 45, d: 0.7 }], algo: "floating" },
    { dots: [{ a: 170, d: 0.6 }], algo: "triadic" },
  ];
  const presetBg = (p: Json) => { const c = dsurfTheme.harmonize(p.dots, p.algo).slice(0, 3).map((d) => dsurfTheme.dotColor(d, "light")); return c.length > 1 ? `linear-gradient(135deg, ${c.join(", ")})` : c[0]; };

  const tp = $derived(sd.tp!);
  const t = $derived(tp.theme);
  const ws = $derived(sd.S.workspaces.find((w: Json) => w.id === tp.ws));
  const dark = $derived((void sd.S, dsurfTheme.isDark()));
  const dots = $derived(dsurfTheme.harmonize(t.dots, t.algo).slice(0, 3));
  const colors = $derived(dots.map((d) => dsurfTheme.dotColor(d, t.mode === "auto" ? (dark ? "dark" : "light") : t.mode)));

  let sendTimer = 0;
  function send() {
    clearTimeout(sendTimer);
    const theme = $state.snapshot(t), w = tp.ws, color = colors[0];
    sendTimer = window.setTimeout(() => api("space_theme", { workspace: w, theme, color }), 50);
  }
  // Sent after the change has been drawn (colors follows it).
  const change = (fn: () => void) => { fn(); queueMicrotask(send); };

  let pad: HTMLDivElement;
  let dragDot = -1;
  function padPoint(e: PointerEvent | MouseEvent) {
    const r = pad.getBoundingClientRect();
    const x = (e.clientX - r.left) / r.width * 2 - 1, y = (e.clientY - r.top) / r.height * 2 - 1;
    return { a: (Math.atan2(y, x) * 180 / Math.PI + 90 + 360) % 360, d: Math.min(1, Math.hypot(x, y)) };
  }
  function down(e: PointerEvent) {
    const el = e.target as HTMLElement;
    const hit = el.classList.contains("dot") ? Number(el.dataset.i) : -1;
    if (hit > 0 && t.algo !== "floating") return; // derived dots follow the first
    change(() => {
      if (hit >= 0) dragDot = hit;
      else if (t.algo === "floating" && t.dots.length < 3) { t.dots.push(padPoint(e)); dragDot = t.dots.length - 1; }
      else { dragDot = 0; t.dots[0] = padPoint(e); }
    });
    pad.setPointerCapture(e.pointerId);
  }
  function place(d: { a: number; d: number }) {
    const rad = (d.a - 90) * Math.PI / 180; // 0° at the top
    return { left: 50 + Math.cos(rad) * d.d * 50 + "%", top: 50 + Math.sin(rad) * d.d * 50 + "%" };
  }
</script>

<div id="theme-panel" class="card pop" role="dialog" aria-label="Space theme">
  <div class="head"><Icon name="palette" cls="accent-ic" /><span>Space theme</span><span class="grow"></span><span class="muted" id="theme-space">{#if ws}<Glyph v={ws.icon} cls="sm" />{" " + ws.name}{/if}</span></div>
  <div id="pad" class:dark role="application" title="Click to add a colour (up to 3) · drag to move · double-click a dot to remove it" bind:this={pad}
    onpointerdown={down}
    onpointermove={(e) => { if (dragDot >= 0) change(() => (t.dots[dragDot] = padPoint(e))); }}
    onpointerup={() => (dragDot = -1)}
    ondblclick={(e) => { const el = e.target as HTMLElement; if (!el.classList.contains("dot")) return; const i = Number(el.dataset.i); if (i > 0 && t.algo === "floating") change(() => t.dots.splice(i, 1)); }}>
    {#each dots as d, i (i)}
      {@const p = place(d)}
      <div class="dot" class:primary={i === 0} class:derived={t.algo !== "floating" && i > 0} data-i={i} style:left={p.left} style:top={p.top} style:background={colors[i]}></div>
    {/each}
  </div>
  <div class="algos" id="algos">
    {#each ALGOS as [id, name] (id)}<button aria-pressed={t.algo === id} onclick={() => change(() => { t.algo = id; if (id !== "floating") t.dots = t.dots.slice(0, 1); })}>{name}</button>{/each}
  </div>
  <div class="trow"><span>Opacity</span><input aria-label="Opacity" type="range" class="range" id="t-opacity" min="0" max="100" value={Math.round(t.opacity * 100)} style:--fill="{Math.round(t.opacity * 100)}%" oninput={(e) => change(() => (t.opacity = Number(e.currentTarget.value) / 100))} /></div>
  <div class="trow"><span>Texture</span><input aria-label="Texture" type="range" class="range" id="t-texture" min="0" max="100" value={Math.round(t.texture * 100)} style:--fill="{Math.round(t.texture * 100)}%" oninput={(e) => change(() => (t.texture = Number(e.currentTarget.value) / 100))} /></div>
  <div class="trow"><span>Mode</span><div class="seg" id="t-mode">{#each [["auto", "Auto"], ["light", "Light"], ["dark", "Dark"]] as [v, name] (v)}<button data-v={v} aria-pressed={t.mode === v} onclick={() => change(() => (t.mode = v))}>{name}</button>{/each}</div></div>
  <div class="presets" id="presets">
    {#each PRESETS as p, i (i)}<button title="Preset" aria-label="Preset" style:background={presetBg(p)} onclick={() => change(() => Object.assign(t, JSON.parse(JSON.stringify(p))))}></button>{/each}
  </div>
  <div class="foot"><button class="btn ghost" id="t-reset" onclick={() => change(resetTheme)}>Reset</button><button class="btn primary" id="t-done" onclick={() => (sd.tp = null)}>Done</button></div>
</div>
