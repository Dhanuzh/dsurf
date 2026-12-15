<script lang="ts">
  // dsurf Notes: Markdown notes in folders, with tags, favourites, a
  // formatting toolbar, live preview, autosave and version history. The
  // files live in the notes folder (Documents/dsurf Notes).
  import Icon from "../lib/Icon.svelte";
  import Nav from "./Nav.svelte";
  import List from "./List.svelte";
  import Editor from "./Editor.svelte";
  import History from "./History.svelte";
  import { api } from "../lib/bridge";
  import { flush, nt, openNew } from "./state.svelte";

  let search: HTMLInputElement;
  function keys(e: KeyboardEvent) {
    const tg = e.target as Element;
    const typing = tg.matches("input, textarea, select");
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "n") { e.preventDefault(); openNew(); return; }
    if (e.key === "Escape") {
      if (nt.hist) { nt.hist = null; nt.version = null; return; }
      if (typing) { (tg as HTMLElement).blur(); return; }
      flush();
      dsurfClosePage(api, true);
      return;
    }
    if (typing) return;
    if (e.key === "/") { e.preventDefault(); search.focus(); }
  }
</script>

<svelte:document onkeydown={keys} />
<svelte:window onbeforeunload={() => flush()} />

<div class="grain"></div>
<header class="bar">
  <span class="logo"><Icon name="notepad" /></span><span class="title">Notes</span>
  <span class="grow"></span>
  <input id="search" class="input nt-search" type="search" placeholder="Search notes  /" aria-label="Search notes" spellcheck="false" bind:this={search} bind:value={nt.q} />
  <button class="btn primary small" id="new" title="New note (Ctrl+N)" onclick={() => openNew()}><Icon name="plus" cls="sm" /> New note</button>
  <button class="icon-btn" id="close" title="Close (Esc)" aria-label="Close" onclick={() => { flush(); dsurfClosePage(api); }}><Icon name="x" /></button>
</header>
<div class="lib nt">
  <nav class="lib-tabs nt-nav" id="nav" aria-label="Folders and tags">{#if nt.H}<Nav />{/if}</nav>
  <section class="nt-list" id="list" aria-label="Notes">{#if nt.H}<List />{/if}</section>
  <main class="nt-editor" id="editor" aria-label="Editor">{#if nt.H}<Editor />{/if}</main>
</div>
{#if nt.hist}<History />{/if}
{#if nt.menu}
  <div class="menu-pop" style:top="{nt.menu.top}px" style:left="{nt.menu.left}px">
    {#each nt.menu.items as [label, fn] (label)}<button onclick={() => { nt.menu = null; fn(); }}>{label}</button>{/each}
  </div>
{/if}
<div id="toast" hidden={!nt.toast} role="status">{#if nt.toast}<Icon name="check-circle" cls="sm" /><span>{nt.toast}</span>{/if}</div>
