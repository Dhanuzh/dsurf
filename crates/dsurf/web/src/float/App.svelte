<script lang="ts">
  // dsurf floating command bar: address field, tab switcher and command
  // palette in one (opened with Ctrl+L / Ctrl+T / Ctrl+K or by clicking the
  // sidebar address).
  import { tick } from "svelte";
  import Icon from "../lib/Icon.svelte";
  import Favicon from "./Favicon.svelte";
  import { api } from "../lib/bridge";
  import { TARGET_ICON } from "./data";
  import { bar, close, keep, onInput, onPaste, onKey, pick, type Item } from "./state.svelte";

  let card: HTMLDivElement;
  let list: HTMLDivElement;
  let swBox = $state<HTMLDivElement>();
  let copyBtn = $state<HTMLButtonElement>();

  // Bold runs: the typed words wherever they occur (Zen/Firefox), or the
  // fuzzy-matched letters.
  function runs(text: string, on: boolean[]): [string, boolean][] {
    const out: [string, boolean][] = [];
    [...text].forEach((ch, k) => {
      const b = !!on[k];
      if (out.length && out[out.length - 1][1] === b) out[out.length - 1][0] += ch; else out.push([ch, b]);
    });
    return out;
  }
  function byWords(text: string): [string, boolean][] {
    const low = text.toLowerCase();
    const on = new Array(text.length).fill(false);
    for (const w of bar.words) for (let k = low.indexOf(w); k !== -1; k = low.indexOf(w, k + 1)) for (let j = k; j < k + w.length; j++) on[j] = true;
    return runs(text, on);
  }
  function byAt(it: Item): [string, boolean][] {
    const set = new Set(it.at);
    return runs(it.text, [...it.text].map((_, k) => set.has(k)));
  }
  const heads = $derived(bar.items.map((it, i) => !bar.plain && (i === 0 || bar.items[i - 1].group !== it.group)));

  // The overlay is opaque: keep it exactly as tall as the card.
  let lastHeight = 0;
  function reportSize() {
    requestAnimationFrame(() => {
      const h = card.offsetHeight; // layout size (ignores the open animation's scale)
      if (h !== lastHeight) { lastHeight = h; api("float_size", { height: h }); }
    });
  }
  $effect(() => {
    void bar.items; void bar.sel; void bar.view; void bar.cards; void bar.share; void bar.site; void bar.hint;
    tick().then(() => {
      (bar.view === "switch" ? swBox : list)?.querySelector(".sel")?.scrollIntoView({ block: "nearest" });
      reportSize();
    });
  });
  $effect(() => { if (bar.view === "share" && bar.share) tick().then(() => copyBtn?.focus()); });

  // A tab with no title yet reads as its site and page, not a raw URL.
  const swHost = (u: string) => (u || "").replace(/^https?:\/\/(www\.)?/, "").split(/[/?#]/)[0];
  function swLabel(t: { title?: string; url: string }) {
    const title = (t.title || "").trim();
    if (title && title !== t.url && !/^https?:\/\//.test(title)) return title;
    if (!t.url || /^dsurf:|localhost\/newtab|^about:blank/.test(t.url)) return "New tab";
    const rest = t.url.replace(/^https?:\/\/[^/]+/, "").replace(/^\/$/, "");
    let tail = rest;
    try { tail = decodeURIComponent(rest.replace(/\+/g, " ")); } catch { /* keep as is */ }
    return swHost(t.url) + (tail ? " " + tail.slice(0, 80) : "");
  }

  // Close when the user moves on (clicks the page or sidebar). Only once the
  // bar really had focus: keys may be forwarded to it without OS focus.
  // dsurf leaving the foreground (another app, a locked screen) does not
  // close it (checked by dsurf).
  let hadFocus = false;
  function blurred() { setTimeout(() => { if (hadFocus && !document.hasFocus()) { keep(); api("float_close", { focus_content: false, blur: true }); } }, 150); }
  function docKey(e: KeyboardEvent) {
    if ((bar.mode === "share" || bar.mode === "switch") && e.key === "Escape") { e.preventDefault(); close(); }
  }
</script>

<svelte:window onfocus={() => (hadFocus = true)} onblur={blurred} />
<svelte:document onkeydown={docKey} />

{#snippet bold(r: [string, boolean][])}{#each r as [t, b], k (k)}{#if b}<b class="hit">{t}</b>{:else}{t}{/if}{/each}{/snippet}

<div id="bar" role="dialog" aria-label="Command bar" bind:this={card} style:--site={bar.site?.color}>
  <div id="field" hidden={bar.view !== "bar"}>
    <span id="mode-icon" aria-hidden="true"><Icon name={bar.icon} /></span>
    <span id="site-chip" hidden={!bar.site}>{bar.site?.name ?? ""}</span>
    <input id="q" spellcheck="false" autocomplete="off" aria-label="Search, address or command" placeholder={bar.placeholder} bind:this={bar.q} oninput={onInput} onpaste={onPaste} onkeydown={onKey} />
    <span id="site-hint" hidden={!bar.hint}><span>{bar.hint}</span><kbd>Tab</kbd></span>
  </div>
  <div id="list" role="listbox" class:plain={bar.plain} hidden={bar.view !== "bar" || !bar.items.length} bind:this={list}>
    {#each bar.items as it, i (i)}
      {#if heads[i]}<div class="group">{it.group}</div>{/if}
      <div class="item" class:sel={i === bar.sel} role="option" aria-selected={i === bar.sel} tabindex="-1" onmousedown={(e) => { e.preventDefault(); pick(i, e.altKey); }}>
        {#if it.fav}<Favicon t={it.fav} />{:else}<span class="icon">{#if it.icon}<Icon name={it.icon} />{/if}</span>{/if}
        <span class="text">{#if it.host !== undefined}{@render bold(byWords(it.text))}{#if it.host}<span class="sep">{" — "}</span><span class="host">{@render bold(byWords(it.host))}</span>{/if}{:else if it.at && it.at.length}{@render bold(byAt(it))}{:else}{it.text}{/if}{#if it.sub}<span class="sub">{it.sub}</span>{/if}</span>
        {#if it.kbd}<span class="kbd">{it.kbd}</span>{/if}
        {#if it.action}<span class="action">{it.action}</span>{/if}
        <span class="go"><Icon name="arrow-right" cls="sm" /></span>
      </div>
    {/each}
  </div>
  <div id="hint" hidden={bar.view !== "bar"}><span><kbd>Enter</kbd> open</span><span><kbd>Alt</kbd>+<kbd>Enter</kbd> new tab</span><span><kbd>Ctrl</kbd>+<kbd>Enter</kbd> ask</span><span><kbd>Tab</kbd> commands</span><span><kbd>%</kbd> tabs</span><span><kbd>*</kbd> bookmarks</span><span><kbd>^</kbd> history</span><span class="grow"></span><span><kbd>Esc</kbd></span></div>
  <div id="share" hidden={bar.view !== "share"}>
    {#if bar.share}
      {@const d = bar.share}
      <!-- SVG generated by dsurf (rects only) -->
      <div class="qr">{#if d.qr}{@html d.qr}{/if}</div>
      <div class="info">
        <div class="head"><Icon name="export" cls="lg" /><span class="t">{d.title || "Share page"}</span><button class="close-x" aria-label="Close" onclick={() => close()}><Icon name="x" cls="sm" /></button></div>
        <div class="url"><span>{d.url}</span><button class="btn primary" bind:this={copyBtn} onclick={() => { api("copy_url"); close(); }}><Icon name="copy" cls="sm" />Copy</button></div>
        <div class="targets">
          <button class="target" onclick={() => { api("copy_url_markdown"); close(); }}><Icon name="copy" /><span>Markdown</span></button>
          {#if d.system}<button class="target" onclick={() => { close(false); api("share_system"); }}><Icon name="share-network" /><span>More…</span></button>{/if}
          {#each d.targets || [] as t (t.id)}<button class="target" onclick={() => { close(false); api("share_to", { target: t.id }); }}><Icon name={TARGET_ICON[t.id] || "share-network"} /><span>{t.name}</span></button>{/each}
        </div>
        <div class="note">Scan the code to open this page on your phone.</div>
      </div>
    {/if}
  </div>
  {#if bar.cards}
    <div id="switcher" hidden={bar.view !== "switch"} bind:this={swBox}>
      <div class="sw-head">Switch tab · Tab next · Shift+Tab back · let go of Ctrl to open</div>
      {#each bar.cards as t, k (k)}
        <button class="sw-card" class:sel={k === bar.swSel} type="button" onmousedown={(e) => { e.preventDefault(); api("switch_commit", { index: k }); }}>
          <span class="sw-fav"><Favicon {t} /></span><span class="sw-title">{swLabel(t)}</span><span class="sw-host">{swHost(t.url)}</span>
        </button>
      {/each}
    </div>
  {/if}
</div>
