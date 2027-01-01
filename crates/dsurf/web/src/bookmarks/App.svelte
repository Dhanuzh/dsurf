<script lang="ts">
  // dsurf bookmarks bar: a thin strip above the page that opens on hover.
  import { onMount, tick } from "svelte";
  import Icon from "../lib/Icon.svelte";
  import { api } from "../lib/bridge";
  import { host } from "../lib/util";
  import { bar, type Json } from "./state.svelte";

  let items: HTMLDivElement | undefined = $state();
  let more = $state(false);
  let overflowAt = $state(Infinity);
  let open = $state(false);
  let broken = $state<Record<string, boolean>>({});

  const origin = (u: string) => { try { const x = new URL(u); return x.protocol === "https:" ? x.origin : ""; } catch { return ""; } };

  // Items that do not fit move into the » overflow (listed in the command bar).
  async function fit() {
    overflowAt = Infinity;
    more = false;
    await tick();
    if (!items) return;
    const max = items.getBoundingClientRect().right;
    if (max <= 0) return;
    const kids = [...items.querySelectorAll(".bm")];
    const i = kids.findIndex((k) => k.getBoundingClientRect().right > max - 2);
    if (i >= 0) { overflowAt = i; more = true; }
  }
  // Solid while it lies over the page: also until it has slid back.
  let shut = 0;
  $effect(() => {
    clearTimeout(shut);
    if (bar.pulled || bar.little) open = true;
    else shut = window.setTimeout(() => (open = false), 240);
  });
  $effect(() => { void bar.drawn; if (!bar.little) requestAnimationFrame(fit); });

  // Hover: open now, close a moment after the pointer leaves.
  let closeTimer = 0;
  onMount(() => {
    const root = document.documentElement;
    const enter = () => { clearTimeout(closeTimer); api("topbar_hover", { on: true }); };
    const leave = () => { clearTimeout(closeTimer); closeTimer = window.setTimeout(() => api("topbar_hover", { on: false }), 300); };
    const moved = () => { if (!bar.pulled && !bar.little) api("topbar_hover", { on: true }); };
    root.addEventListener("mouseenter", enter);
    root.addEventListener("mouseleave", leave);
    document.addEventListener("mousemove", moved, { passive: true });
    const sized = () => { if (!bar.little) fit(); };
    addEventListener("resize", sized);
    return () => {
      root.removeEventListener("mouseenter", enter);
      root.removeEventListener("mouseleave", leave);
      document.removeEventListener("mousemove", moved);
      removeEventListener("resize", sized);
    };
  });
  $effect(() => {
    document.body.classList.toggle("open", open);
    document.body.classList.toggle("pulled", bar.pulled);
    document.body.classList.toggle("little", bar.little);
    document.body.classList.toggle("loading", bar.loading);
  });

  // Little window title: the page's icon, domain and title.
  const lt = $derived.by(() => {
    const S = bar.S;
    if (!bar.little || !S) return null;
    const nav = S.nav || {};
    const h = host(nav.url || "");
    const ws = (S.workspaces || []).find((w: Json) => w.id === S.current);
    const tab = ws && [...ws.tabs, ...ws.pinned].find((t: Json) => t.id === S.active);
    let src = tab && /^https:/.test(tab.favicon || "") ? tab.favicon : "";
    if (!src) src = origin(nav.url || "");
    return { host: h || "New tab", title: nav.title && nav.title !== h ? nav.title : "", src };
  });
  let ltBroken = $state("");
</script>

<div id="grip"><i></i></div>
<div id="bar" role="toolbar" tabindex="-1" ondblclick={(e) => { if (!(e.target as Element).closest("button")) api("window_maximize"); }}>
  <div id="little-title" hidden={!bar.little}>
    <span id="lt-fav">{#if lt && lt.src && ltBroken !== lt.src}<img alt="" src={lt.src} onerror={() => (ltBroken = lt.src)} />{/if}</span><span id="lt-host">{lt ? lt.host : ""}</span><span id="lt-title">{lt ? lt.title : ""}</span>
  </div>
  <div id="items" hidden={bar.little} bind:this={items}>
    {#if bar.list && !bar.list.length}
      <span class="hint">Bookmark pages with Ctrl+D and they show up here</span>
    {/if}
    {#each bar.list || [] as n, i (n.id ?? i)}
      <button class="bm" class:hidden={i >= overflowAt} title={n.folder ? n.title : `${n.title}\n${n.url}`}
        onclick={(e) => (n.folder ? api("bookmark_folder", { id: n.id }) : api("open_url", { url: n.url, new_tab: e.ctrlKey || e.metaKey }))}
        onauxclick={(e) => { if (e.button === 1 && !n.folder) api("open_url", { url: n.url, new_tab: true }); }}
      >{#if n.folder}<Icon name="folder-simple" />{:else if origin(n.url) && !broken[n.url]}<img src={origin(n.url) + "/favicon.ico"} alt="" onerror={() => (broken[n.url] = true)} />{:else}<span class="letter">{(host(n.url)[0] || "•").toUpperCase()}</span>{/if}<span>{n.title || host(n.url)}</span></button>
    {/each}
  </div>
  <button class="bm" id="more" title="All bookmarks" hidden={!more || bar.little} onclick={() => api("bookmark_folder", { id: 0 })}><Icon name="caret-right" /></button>
  <button class="lt-act" id="lt-copy" title="Copy link" aria-label="Copy link" hidden={!bar.little} onclick={() => api("copy_url")}><Icon name="link-simple" cls="sm" /></button>
  <button class="lt-act" id="lt-expand" title="Open in the main window" aria-label="Open in the main window" hidden={!bar.little} onclick={() => api("little_expand")}><Icon name="corners-out" cls="sm" /></button>
  <div id="wc">
    <span class="sep"></span>
    <button id="w-min" title="Minimize" aria-label="Minimize" onclick={() => api("window_minimize")}><Icon name="minus" cls="sm" /></button>
    <button id="w-max" title="Maximize" aria-label="Maximize" onclick={() => api("window_maximize")}><Icon name="square" cls="xs" /></button>
    <button id="w-close" title="Close window" aria-label="Close window" onclick={() => api("window_close")}><Icon name="x" cls="sm" /></button>
  </div>
</div>
