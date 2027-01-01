<script lang="ts">
  // dsurf Library: history (search, by day, clear ranges), bookmarks,
  // downloads, boosts and recently closed tabs.
  import type { Component } from "svelte";
  import Icon from "../lib/Icon.svelte";
  import { api } from "../lib/bridge";
  import History from "./History.svelte";
  import Bookmarks from "./Bookmarks.svelte";
  import Downloads from "./Downloads.svelte";
  import Boosts from "./Boosts.svelte";
  import Closed from "./Closed.svelte";
  import Saved from "./Saved.svelte";
  import Recall from "./Recall.svelte";
  import FindTabs from "./FindTabs.svelte";
  import { countLinks, lib } from "./state.svelte";

  const TABS: [string, string, string][] = [
    ["all", "magnifying-glass", "Find anything"],
    ["history", "clock-counter-clockwise", "History"],
    ["bookmarks", "bookmarks-simple", "Bookmarks"],
    ["downloads", "download-simple", "Downloads"],
    ["boosts", "magic-wand", "Boosts"],
    ["saved", "browsers", "Saved tabs"],
    ["closed", "arrow-counter-clockwise", "Recently closed"],
    ["tabs", "magnifying-glass", "Find in open tabs"],
  ];
  const VIEWS: Record<string, Component> = { all: Recall, history: History, bookmarks: Bookmarks, downloads: Downloads, boosts: Boosts, closed: Closed, saved: Saved, tabs: FindTabs };
  const counts = $derived.by((): Record<string, number> => {
    const L = lib.L;
    if (!L) return {};
    return { history: L.history.length, bookmarks: countLinks(L.bookmarks), downloads: L.downloads.length, boosts: L.boosts.length, closed: L.closed.length, saved: (L.sets || []).length };
  });
  function pick(id: string) {
    if (lib.tab === id) return;
    lib.tab = id;
    if (lib.q) { lib.q = ""; api("library_query", { text: "" }); }
    lib.switched++;
  }
  const View = $derived(VIEWS[lib.tab]);
</script>

<svelte:document onkeydown={(e) => { if (e.key === "Escape") dsurfClosePage(api, true); }} />

<div class="grain"></div>
<header class="bar">
  <span class="logo"><Icon name="books" /></span><span class="title">Library</span>
  <span class="grow"></span>
  <button class="icon-btn" id="close" title="Close (Esc)" aria-label="Close" onclick={() => dsurfClosePage(api)}><Icon name="x" /></button>
</header>
<div class="lib">
  <div class="lib-tabs" id="tabs" role="tablist" aria-orientation="vertical">
    {#if lib.L}
      {#each TABS as [id, ic, name] (id)}
        <button class="lib-tab" role="tab" aria-selected={id === lib.tab} onclick={() => pick(id)}><span class="tic"><Icon name={ic} cls="sm" /></span><span>{name}</span><span class="n">{counts[id] ?? ""}</span></button>
      {/each}
      <span class="grow"></span>
      <div class="lib-foot">
        {#if lib.L.profile}<Icon name="user-circle" cls="sm" /><span>Profile: {lib.L.profile}</span>{/if}
        <button class="btn ghost small" onclick={() => api("open_settings", { pane: "import" })}><Icon name="tray-arrow-down" cls="sm" />Import…</button>
      </div>
    {/if}
  </div>
  <div class="lib-main" id="main">
    {#key lib.switched}
      <div class="inner" class:anim-rise={lib.switched > 0} id="inner">{#if lib.L}<View />{/if}</div>
    {/key}
  </div>
</div>
<div id="toast" hidden={!lib.toast} role="status">{#if lib.toast}<Icon name="check-circle" cls="sm" /><span>{lib.toast}</span>{/if}</div>
