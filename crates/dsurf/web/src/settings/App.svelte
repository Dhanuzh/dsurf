<script lang="ts">
  import { app, PANES } from "./state.svelte";
  import { api } from "../lib/bridge";
  import { icon } from "../lib/actions";
  import Modal from "./Modal.svelte";
  import Look from "./panes/Look.svelte";
  import Tabs from "./panes/Tabs.svelte";
  import OpenTabs from "./panes/OpenTabs.svelte";
  import Spaces from "./panes/Spaces.svelte";
  import Glance from "./panes/Glance.svelte";
  import Search from "./panes/Search.svelte";
  import Startup from "./panes/Startup.svelte";
  import Agent from "./panes/Agent.svelte";
  import Privacy from "./panes/Privacy.svelte";
  import Passwords from "./panes/Passwords.svelte";
  import Details from "./panes/Details.svelte";
  import Profiles from "./panes/Profiles.svelte";
  import Sync from "./panes/Sync.svelte";
  import Import from "./panes/Import.svelte";
  import Extensions from "./panes/Extensions.svelte";
  import Mods from "./panes/Mods.svelte";
  import Shortcuts from "./panes/Shortcuts.svelte";
  import About from "./panes/About.svelte";
  import { tick, type Component } from "svelte";

  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const BODY: Record<string, Component<any>> = {
    look: Look, tabs: Tabs, opentabs: OpenTabs, spaces: Spaces, glance: Glance, search: Search, startup: Startup, agent: Agent,
    privacy: Privacy, passwords: Passwords, details: Details, profiles: Profiles, sync: Sync, import: Import,
    extensions: Extensions, mods: Mods, shortcuts: Shortcuts, about: About,
  };

  let main: HTMLElement;
  let content: HTMLElement | undefined = $state();
  let hits = $state(1);

  function show(id: string) {
    app.pane = id;
    app.query = "";
    main.scrollTop = 0;
  }

  // Nav entries with a group heading (or a separator) where the group changes.
  const nav = $derived.by(() => {
    const out: ({ head: string } | { id: string; ic: string; name: string })[] = [];
    let group: string | null = null;
    for (const [id, ic, name, g] of PANES) {
      if (g !== group) { group = g; out.push({ head: g }); }
      out.push({ id, ic, name });
    }
    return out;
  });
  const title = $derived((PANES.find((p) => p[0] === app.pane) || PANES[0])[2]);

  // Search: every pane is drawn and only matching rows show; count them.
  $effect(() => {
    void app.query; void app.D;
    tick().then(() => { hits = content ? content.querySelectorAll(".hit").length : 0; });
  });

  // Shortcut recorder and Esc.
  const CODE_NAMES: Record<string, string> = { ArrowLeft: "Left", ArrowRight: "Right", ArrowUp: "Up", ArrowDown: "Down", Equal: "=", Minus: "-",
    Comma: ",", Period: ".", Slash: "/", BracketLeft: "[", BracketRight: "]", Semicolon: ";", Quote: "'", Backquote: "`",
    Tab: "Tab", PageUp: "PageUp", PageDown: "PageDown", Space: "Space" };
  function keydown(e: KeyboardEvent) {
    const sc = app.recording;
    if (!sc) {
      if (e.key === "Escape" && !app.modal) dsurfClosePage(api, true);
      else if (e.key === "Escape") app.modal = null;
      return;
    }
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "Escape") { app.recording = null; return; }
    if (e.key === "Backspace" || e.key === "Delete") { app.recording = null; api("shortcut_set", { command: sc.command, combo: "" }); return; }
    if (["Control", "Shift", "Alt", "Meta"].includes(e.key)) return;
    let key: string | null = null;
    if (/^Key[A-Z]$/.test(e.code)) key = e.code.slice(3);
    else if (/^Digit\d$/.test(e.code)) key = e.code.slice(5);
    else if (/^F\d{1,2}$/.test(e.code)) key = e.code;
    else key = CODE_NAMES[e.code] || null;
    if (!key) return;
    const combo = (e.ctrlKey || e.metaKey ? "Ctrl+" : "") + (e.altKey ? "Alt+" : "") + (e.shiftKey ? "Shift+" : "") + key;
    app.recording = null;
    app.justSet[sc.command] = combo;
    api("shortcut_set", { command: sc.command, combo });
  }
</script>

<svelte:window onkeydowncapture={keydown} />

<div class="grain"></div>
<nav id="nav">
  <div id="nav-head">
    <span class="logo" use:icon={["gear-six"]}></span><span class="title">Settings</span>
  </div>
  <input id="search" class="input" type="search" placeholder="Search settings" aria-label="Search settings" spellcheck="false"
    value={app.query} oninput={(e) => (app.query = e.currentTarget.value.trim().toLowerCase())} />
  <div id="nav-list" role="tablist" aria-orientation="vertical">
    {#each nav as n, i (i)}
      {#if "head" in n}
        <div class={n.head ? "nav-group" : "nav-group sep"}>{n.head}</div>
      {:else}
        <button class="nav-item" role="tab" title={n.name} aria-selected={n.id === app.pane && !app.query} onclick={() => show(n.id)}>
          <span class="nic" use:icon={[n.ic, "sm"]}></span><span>{n.name}</span>
        </button>
      {/if}
    {/each}
  </div>
  <div class="grow"></div>
  <button id="close" class="btn" title="Close settings (Esc)" onclick={() => dsurfClosePage(api)}>Close</button>
</nav>
<main id="main" tabindex="-1" bind:this={main}>
  {#if app.D}
    {#if app.query}
      <div id="content" class="searching" bind:this={content}>
        <h1>Results for “{app.query}”</h1>
        {#each PANES as [id, , name] (id)}
          {@const Body = BODY[id]}
          <section class="pane-sec">
            <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
            <h2 class="sec-title" style="cursor: default" onclick={() => show(id)}>{name}</h2>
            <Body {show} />
          </section>
        {/each}
        {#if !hits}<p class="lead">Nothing matches. Try other words.</p>{/if}
      </div>
    {:else}
      {#key app.pane}
        {@const Body = BODY[app.pane] || Look}
        <div id="content" class="anim-rise" bind:this={content}>
          <div class="pane-title"><h1>{title}</h1></div>
          <Body {show} />
        </div>
      {/key}
    {/if}
  {/if}
</main>
<Modal />
{#if app.toast}
  <div id="toast" role="status" aria-live="polite"><span use:icon={["check-circle", "sm"]}></span><span>{app.toast}</span></div>
{/if}
