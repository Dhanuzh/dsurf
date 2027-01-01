<script lang="ts">
  import Customize from "./Customize.svelte";
  import Foot from "./Foot.svelte";
  import Search from "./Search.svelte";
  import TileRow from "./TileRow.svelte";
  import Widgets from "./Widgets.svelte";
  import Icon from "../lib/Icon.svelte";
  import { api } from "../lib/bridge";
  import { aiOn } from "../lib/ai";
  import { BGS } from "./background";
  import { IN_TAB, st } from "./state.svelte";
  import { onMount } from "svelte";

  // The header: greeting, date and time (and the space), and the calm
  // layout's time with its period small.
  const greet = $derived.by(() => {
    const h = st.now.getHours();
    return h < 5 ? "Good night" : h < 12 ? "Good morning" : h < 18 ? "Good afternoon" : "Good evening";
  });
  const date = $derived(st.now.toLocaleDateString(undefined, { weekday: "long", month: "long", day: "numeric" }));
  const time = $derived(st.now.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" }));
  const timeParts = $derived(new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" }).formatToParts(st.now));

  // Background: what shows behind the page, and whether it is the sky.
  const b = $derived(st.bg);
  const img = $derived(b.kind === "image" && !!b.image);
  const css = $derived(img ? `url(${b.image}) center / cover no-repeat` : (BGS[b.kind] || BGS.sky)[1]);
  const sky = $derived(!img && (b.kind === "sky" || !BGS[b.kind]));
  const calm = $derived(st.layout.style === "sky");
  $effect(() => {
    document.body.classList.toggle("sky-bg", sky);
    document.body.classList.toggle("calm", calm);
    // Light text on pictures and dark presets.
    document.body.classList.toggle("on-picture", img || ["aurora", "dusk", "ocean", "forest"].includes(b.kind));
  });

  let stage: HTMLElement;
  let canvas: HTMLCanvasElement;
  let mark: HTMLElement;
  let skyKey = "";
  function drawSky(force = false) {
    if (!sky) return;
    const scene = dsurfTheme.isDark() ? "night" : "day";
    const key = `${scene}|${stage.clientWidth}x${stage.clientHeight}|${devicePixelRatio}|${document.body.classList.contains("calm")}`;
    if (!force && key === skyKey) return;
    skyKey = key;
    document.body.dataset.scene = scene;
    const m = mark.getBoundingClientRect();
    // Hold the sky calmer behind the name and the time under it.
    const quiet = m.width ? { x: m.left + m.width / 2, y: m.top + m.height * 0.8, rx: Math.min(m.width, 620) * 0.8, ry: m.height * 1.9 } : null;
    dsurfSky.draw(canvas, scene, quiet).catch((e) => console.error("sky:", (e && e.message) || e));
  }
  // Redraw when the sky shows, the layout changes, the theme changes or data arrives.
  $effect(() => { void sky; void calm; void st.S; void st.D; queueMicrotask(() => drawSky()); });

  if (IN_TAB) document.title = "New tab";
  onMount(() => {
    const t = setInterval(() => (st.now = new Date()), 1000 * 15);
    let r = 0;
    const resize = () => { clearTimeout(r); r = window.setTimeout(() => drawSky(), 120); };
    // Over a page, Esc closes the Start page.
    const esc = (e: KeyboardEvent) => { if (e.key === "Escape" && !IN_TAB) api("dock_close"); };
    addEventListener("resize", resize);
    document.addEventListener("keydown", esc);
    return () => { clearInterval(t); removeEventListener("resize", resize); document.removeEventListener("keydown", esc); };
  });

  // Quick actions: each runs a real dsurf command.
  const CHIPS: [string, string, () => void][] = [
    ["sparkle", "Ask the agent", () => api("toggle_agent")],
    ["tree-structure", "Research a topic", () => api("open_work")],
    ["note-pencil", "New note", () => api("open_hub", { pane: "notes" })],
    ["list-checks", "Tasks", () => api("open_tasks")],
  ];
</script>

<div class="sky-stage" id="sky-stage" hidden={!sky} bind:this={stage}><canvas id="sky" aria-hidden="true" bind:this={canvas}></canvas></div>
<div class="start-bg" id="start-bg" hidden={!css} style:background={css || null}></div>
<div class="start-dim" id="start-dim" style:opacity={img ? String(b.dim) : "0"}></div>
<div class="grain"></div>
<div class="start-tools">
  <button class="icon-btn" id="customize" title="Customize this page" aria-label="Customize this page" aria-expanded={st.customOpen}
    onclick={() => (st.customOpen = !st.customOpen)}><Icon name="sliders-horizontal" /></button>
  <!-- In a tab the corner button closes the tab; over the page it closes the Start page. -->
  <button class="icon-btn" id="close" title={IN_TAB ? "Close tab" : "Close"} aria-label="Close"
    onclick={() => api(IN_TAB ? "close_tab" : "dock_close")}><Icon name="x" /></button>
</div>
<Customize />
<main class="start">
  <div class="sky-mark" id="sky-mark" aria-hidden="true" bind:this={mark}>dsurf</div>
  <p class="sky-when" id="sky-when">
    <time id="sky-time" datetime={st.now.toISOString()}>{#each timeParts as p, i (i)}{#if p.type === "dayPeriod"}<span class="period">{p.value}</span>{:else}{p.value}{/if}{/each}</time><span class="sky-date" id="sky-date">{date}</span>
  </p>
  <header class="start-head">
    <div class="greet" id="greet">{greet}</div>
    <div class="when" id="when">{st.D && st.D.space ? `${date} · ${time} · ${st.D.space}` : `${date} · ${time}`}</div>
  </header>
  <Search />
  <div class="chips" id="chips">
    {#each aiOn(st.S) ? CHIPS : CHIPS.slice(2) as [i, label, run] (label)}
      <button class="chip" onclick={run}><Icon name={i} cls="sm" /><span>{label}</span></button>
    {/each}
  </div>
  {#if st.D}
    <TileRow />
    <Widgets />
    <Foot />
  {:else}
    <div class="tiles" id="tiles"></div>
    <div class="widgets" id="widgets"></div>
    <div class="sky-foot" id="sky-foot"></div>
  {/if}
</main>
