<script lang="ts">
  import Select from "../ui/Select.svelte";
  import Row from "../ui/Row.svelte";
  import Toggle from "../ui/Toggle.svelte";
  import Seg from "../ui/Seg.svelte";
  import Range from "../ui/Range.svelte";
  import { app } from "../state.svelte";
  import { api, apiRefresh, setPref } from "../../lib/bridge";
  import { words } from "../../lib/actions";

  let { show }: { show: (id: string) => void } = $props();
  const P = $derived(app.D.prefs);
  const ACCENTS: [string, string][] = [["", "Graphite (no accent)"], ["space", "Space colour"], ["#8b7cf6", "Violet"], ["#5b8def", "Blue"], ["#2fb8a6", "Teal"], ["#4caf6a", "Green"],
    ["#e0a43a", "Amber"], ["#e8664d", "Coral"], ["#e05c9a", "Pink"]];
  const right = $derived(!!(app.S && app.S.sidebar_right));
</script>

<h2>Theme</h2>
<div class="group">
  <div class="row stack" use:words={["theme light dark automatic system appearance", app.query]}>
    <div class="cards">
      {#each [["system", "Automatic"], ["light", "Light"], ["dark", "Dark"]] as [v, name] (v)}
        <button class="tcard" aria-pressed={P.theme_mode === v} onclick={() => setPref({ theme_mode: v })}>
          <div class="pv {v}"><div class="sb"><i></i><i></i><i></i></div><div class="pg"></div></div>
          <div class="name">{name}</div>
        </button>
      {/each}
    </div>
  </div>
  <Seg key="motion" title="Animations" desc="dsurf's own screens (sidebar, command bar, menus). Follow Windows uses the Animation effects setting; websites always follow Windows."
    options={[["system", "Follow Windows"], ["on", "Always"], ["off", "Off"]]} />
  <Seg key="dark_style" title="Dark theme style" desc="Black is the default; Grey is softer; Colorful tints dark surfaces with the space colour."
    options={[["night", "Black"], ["default", "Grey"], ["colorful", "Colorful"]]} />
  <Row title="Accent colour" desc="Graphite keeps the interface neutral: what is on is simply the brightest thing. Space colour follows each space." k="accent color colour highlight">
    <div class="swatches">
      {#each ACCENTS as [c, name] (c)}
        <button class="swatch" class:follow={c === "space"} class:neutral={!c} title={name} aria-label={name}
          aria-pressed={c === (P.accent || "")} style:background={c.startsWith("#") ? c : null} onclick={() => setPref({ accent: c })}></button>
      {/each}
    </div>
  </Row>
  <Row title="Space colours" desc="Gradient, texture and light/dark per space (Zen theme picker). Also from a space's right-click menu.">
    <button class="btn" onclick={() => api("theme_picker")}>Edit space theme…</button>
  </Row>
</div>

<h2>Layout</h2>
<div class="group">
  <Range key="sidebar_width" title="Sidebar width" min={200} max={420} step={4} unit=" px" />
  <Range key="ui_font_size" title="Interface text size" desc="Sidebar, address bar and panels." min={11} max={20} step={1} unit=" px" />
  <Select key="language" title="Language" desc="The most used words of dsurf's own screens; the rest stays in English. Web pages are not changed (use Translate page)." options={[["", "English"], ["ta", "தமிழ் (Tamil)"], ["hi", "हिन्दी (Hindi)"], ["es", "Español"], ["fr", "Français"], ["de", "Deutsch"]]} />
  <Seg key={(v) => { if (v !== right) apiRefresh("toggle_sidebar_side"); }} title="Sidebar position" options={[[false, "Left"], [true, "Right"]]} value={right} />
  <Seg key="new_tab_button" title="New tab button" options={[["list", "After the tabs"], ["top", "Above the tabs"], ["hidden", "Hidden"]]} />
  <Toggle key="domain_only" title="Show only the domain in the address pill" desc="Off shows the full address." />
  <Toggle key="start_page" title="New tab opens the Start page" desc="The sky, the time and the day's figures (or a dashboard of tasks, notes and recent sites: customize it on the page). Typing hands off to the command bar. Off: a new tab opens the command bar over the current page." />
  <Toggle key="glass" title="Glass" desc="Windows 11: the desktop shows through the sidebar, the window frame and the command bar, blurred. Off gives a solid look." />
  <Toggle key="gestures" title="Mouse gestures" desc="Hold the right mouse button and draw: ← back, → forward, ↑ new tab, ↓→ close tab, ↑↓ reload, ↓← reopen closed tab." />
  <Toggle key="sidebar_narrow" title="Icons-only sidebar" desc="A narrow strip with just the tab icons and buttons; hover a tab to see what it is." />
  <Range key="glass_strength" title="Glass strength" desc="Low keeps a strong tint for easy reading; high is clearer glass." min={0} max={100} step={5} unit="%" />
  <Toggle key="bookmarks_bar" title="Show the bookmarks bar" desc="A thin strip above the page that opens on hover: your bookmarks and the window buttons (Ctrl+Shift+B)." />
</div>

<h2>Compact mode</h2>
<div class="group">
  <Row title="Compact mode" desc="Hide the sidebar; it slides in when the pointer touches the window edge. Ctrl+S; Ctrl+Alt+S shows it.">
    <input class="switch" type="checkbox" aria-label="Compact mode" checked={!!(app.S && app.S.compact)} onchange={() => apiRefresh("toggle_compact")} />
  </Row>
  <Toggle key="compact_flash" title="Flash the sidebar when switching tabs" desc="In compact mode, briefly show where you are." />
</div>

<h2>Mods</h2>
<div class="group">
  <Row title="Mods" desc={`${P.mods.filter((m: { enabled: boolean }) => m.enabled).length} of ${P.mods.length} enabled. CSS tweaks for dsurf's own interface.`}>
    <button class="btn" onclick={() => show("mods")}>Manage mods</button>
  </Row>
</div>
