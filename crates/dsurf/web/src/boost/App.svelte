<script lang="ts">
  // dsurf Boost editor: per-site colour tint, filters, dark mode, font,
  // size, case, zap and custom CSS. Edits apply live.
  import Icon from "../lib/Icon.svelte";
  import { api } from "../lib/bridge";
  import { DEFAULT, boost as bs, send } from "./state.svelte";

  const B = $derived(bs.B);
  const none = $derived(!bs.host);
  let codeOpen = $state(false);
  let jsOpen = $state(false);
  let armed = $state(false);
  let css: HTMLTextAreaElement;
  let wheel: HTMLDivElement;

  // Edit the boost and send it (after a short pause).
  function edit(patch: Partial<typeof DEFAULT>) {
    if (!bs.B) return;
    bs.B = { ...bs.B, ...patch };
    send();
  }
  const fill = (v: number, min: number, max: number) => ((v - min) / (max - min)) * 100 + "%";
  const delta = (v: number) => { const d = Math.round((v - 0.5) * 200); return (d > 0 ? "+" : "") + d; };
  const dot = $derived.by(() => {
    if (!B) return { left: "50%", top: "50%", bg: "" };
    const rad = ((B.hue - 90) * Math.PI) / 180;
    const d = B.strength;
    return { left: 50 + Math.cos(rad) * d * 50 + "%", top: 50 + Math.sin(rad) * d * 50 + "%", bg: `hsl(${B.hue} 85% ${70 - d * 20}%)` };
  });
  function wheelPoint(e: PointerEvent) {
    const r = wheel.getBoundingClientRect();
    const x = ((e.clientX - r.left) / r.width) * 2 - 1, y = ((e.clientY - r.top) / r.height) * 2 - 1;
    return { hue: ((Math.atan2(y, x) * 180) / Math.PI + 90 + 360) % 360, strength: Math.min(1, Math.hypot(x, y)) };
  }
  let dragging = false;
  // Keep typed CSS while the field has focus.
  $effect(() => { if (B && css && document.activeElement !== css) css.value = B.css; });
</script>

<svelte:document onkeydown={(e) => { if (e.key === "Escape" && document.activeElement !== css) api("dock_close"); }} />

<div class="grain"></div>
<div class="boost" id="root">
  <div class="site">
    <span class="logo"><Icon name="magic-wand" /></span><span class="h" id="host">{none ? "Boost" : bs.host}</span>
    <input type="checkbox" class="switch" id="enabled" title="Boost on/off for this site" aria-label="Boost on" disabled={none}
      checked={!none && !!B && B.enabled} onchange={(e) => edit({ enabled: e.currentTarget.checked })} />
    <button class="icon-btn" id="close" title="Close (Esc)" aria-label="Close" onclick={() => api("dock_close")}><Icon name="x" /></button>
  </div>
  <div id="none" class="note" hidden={!none}>Boosts work on websites. Open a site, then press Ctrl+Shift+B.</div>
  <div id="editor" hidden={none}>
    <div class="bsec">
      <div class="st"><Icon name="drop" cls="sm accent-ic" /><span>Colour</span><span class="grow"></span><input type="checkbox" class="switch" id="color" aria-label="Tint the page" checked={!!B && B.color} onchange={(e) => edit({ color: e.currentTarget.checked })} /></div>
      <div id="wheel" class:off={!B || !B.color} title="Drag: angle = colour, distance = strength" role="slider" aria-valuenow={B ? Math.round(B.hue) : 0} tabindex="-1" bind:this={wheel}
        onpointerdown={(e) => { if (!B) return; dragging = true; wheel.setPointerCapture(e.pointerId); edit({ ...wheelPoint(e), color: true }); }}
        onpointermove={(e) => { if (dragging && B) edit(wheelPoint(e)); }}
        onpointerup={() => (dragging = false)}><div class="dot" id="wdot" style:left={dot.left} style:top={dot.top} style:background={dot.bg}></div></div>
    </div>
    <div class="bsec">
      <div class="st"><Icon name="sliders-horizontal" cls="sm accent-ic" />Adjust</div>
      {#each [["brightness", "Brightness"], ["saturation", "Saturation"], ["contrast", "Contrast"]] as [k, label] (k)}
        {@const v = B ? (B as unknown as Record<string, number>)[k] : 0.5}
        <div class="slider"><span>{label}</span><input aria-label={label} type="range" class="range" id={k} min="0" max="100" value={Math.round(v * 100)} style:--fill={fill(Math.round(v * 100), 0, 100)}
          oninput={(e) => edit({ [k]: Number(e.currentTarget.value) / 100 })} /><span class="v" id="{k}-v">{delta(v)}</span></div>
      {/each}
      <div class="opt"><span class="grow">Dark mode (smart invert)</span><input type="checkbox" class="switch" id="invert" aria-label="Dark mode" checked={!!B && B.smart_invert} onchange={(e) => edit({ smart_invert: e.currentTarget.checked })} /></div>
    </div>
    <div class="bsec">
      <div class="st"><Icon name="text-aa" cls="sm accent-ic" />Text</div>
      <div class="opt"><span>Font</span><span class="grow"></span>
        <select class="input" id="font" aria-label="Font" onchange={(e) => edit({ font: e.currentTarget.value })}>
          <option value="" selected={!B || !B.font}>Site's own font</option>
          {#each bs.fonts as f (f)}<option value={f} selected={!!B && B.font === f}>{f.split(",")[0]}</option>{/each}
        </select>
      </div>
      <div class="slider"><span>Size</span><input aria-label="Text size" type="range" class="range" id="size" min="50" max="200" step="5" value={B ? B.size : 100} style:--fill={fill(B ? B.size : 100, 50, 200)}
        oninput={(e) => edit({ size: Number(e.currentTarget.value) })} /><span class="v" id="size-v">{B ? B.size : 100}%</span></div>
      <div class="opt"><span class="grow">Case</span>
        <div class="seg case-seg" id="case">{#each [["none", "As written", "Aa"], ["uppercase", "Upper case", "AA"], ["lowercase", "Lower case", "aa"], ["capitalize", "Capitalize", "Ab"]] as [v, t, l] (v)}<button data-v={v} title={t} aria-pressed={!!B && B.case === v} onclick={() => edit({ case: v })}>{l}</button>{/each}</div>
      </div>
    </div>
    <div class="bsec">
      <div class="st"><Icon name="cursor-click" cls="sm accent-ic" /><span>Zap</span><span class="grow"></span><button class="btn" id="zap" onclick={() => api("zap")}>Pick element</button></div>
      <div class="note">Hide anything on this site: click Pick, then the element. Esc cancels.</div>
    </div>
    <div class="bsec">
      <div class="st"><Icon name="code" cls="sm accent-ic" /><span>Code</span><span class="grow"></span>
        <button class="btn" id="code-toggle" onclick={() => { codeOpen = !codeOpen; if (codeOpen) setTimeout(() => css.focus(), 0); }}>{codeOpen ? "Hide" : "Show"}</button></div>
      <textarea aria-label="CSS for this site" class="input code" id="css" hidden={!codeOpen} spellcheck="false" placeholder="/* CSS for this site */" bind:this={css}
        oninput={(e) => edit({ css: e.currentTarget.value })}></textarea>
    </div>
    <div class="bsec">
      <div class="st"><Icon name="code" cls="sm accent-ic" /><span>JavaScript</span><span class="grow"></span>
        <button class="btn" id="js-toggle" onclick={() => (jsOpen = !jsOpen)}>{jsOpen ? "Hide" : bs.js ? "Edit" : "Add"}</button></div>
      {#if jsOpen}
        <textarea aria-label="JavaScript for this site" class="input code" id="js" spellcheck="false" placeholder="// Runs when a page of this site has loaded" bind:value={bs.js}></textarea>
        <div class="note">It can do everything you can do on this site. Paste only code you understand.</div>
        <button class="btn" id="js-save" onclick={() => api("site_script", { host: bs.host, js: bs.js })}>Save</button>
      {/if}
    </div>
    <div class="foot">
      <button class="btn" id="shuffle" title="Random colours" onclick={() => edit({ color: true, hue: Math.round(Math.random() * 360), strength: 0.3 + Math.random() * 0.6,
        saturation: 0.4 + Math.random() * 0.4, contrast: 0.45 + Math.random() * 0.2 })}><Icon name="arrows-clockwise" cls="sm" />Shuffle</button>
      <button class="btn" id="reset" onclick={() => { if (bs.B) { bs.B = { ...DEFAULT, enabled: bs.B.enabled }; send(); } }}>Reset edits</button>
      <span class="grow"></span>
      <button class="btn danger" id="delete" onclick={() => { if (!armed) { armed = true; return; } armed = false; api("boost_delete", { host: bs.host }); }}>{armed ? "Click again to delete" : "Delete boost"}</button>
    </div>
  </div>
</div>
<div id="toast" hidden={!bs.toast} role="status">{bs.toast}</div>
