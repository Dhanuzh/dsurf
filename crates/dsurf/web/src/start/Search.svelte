<script lang="ts">
  // Search right here: suggestions (history, bookmarks) open under the
  // field; Enter or a click goes there. "yt" or "github.com" then Tab
  // searches that site; typing the start of a site you use completes its
  // address (search.js holds the sites).
  import { onMount } from "svelte";
  import Favicon from "./Favicon.svelte";
  import { api } from "../lib/bridge";
  import { aiOn, offered } from "../lib/ai";
  import { linksIn, openText } from "../lib/links";
  import Icon from "../lib/Icon.svelte";
  import { host } from "../lib/util";
  import { allTabs, searchHooks, st, type Json } from "./state.svelte";

  type Item = { icon?: string; url?: string; text: string; sub?: string; tag?: string; go?: string; key?: string; run?: () => void };

  let q: HTMLInputElement;
  let site = $state.raw<DsurfSite | null>(null);
  let items = $state.raw<Item[]>([]);
  let sel = $state(0);
  let hint = $state.raw<DsurfSite | null>(null);
  let typed: string | null = null, filled: string | null = null, canFill = false;
  let sugQ = "", sugHits: Json[] = [], sugMarks: Json[] = [], sugWeb: string[] = [], sugWebFor = "";
  let sugTimer = 0;

  const go = (text: string) => { if (text.trim()) api("start_go", { text: text.trim() }); };
  const looksLikeUrl = (t: string) => /^[a-z][a-z0-9+.-]*:\/\//i.test(t) || (/^[^\s]+\.[a-z]{2,}(\/.*)?$/i.test(t) && !t.includes(" "));
  const rawValue = () => (filled !== null && q.value === filled ? typed! : q.value);
  const clearFill = () => { typed = filled = null; };

  function siteCandidate(): DsurfSite | null {
    const v = q.value;
    if (site || !v) return null;
    return siteMatch(rawValue()) || siteMatch(v);
  }
  const updateSiteHint = () => (hint = siteCandidate());
  function setSite(s: DsurfSite | null) {
    site = s;
    clearFill();
    q.value = "";
    sugQ = "";
    sel = 0;
    updateSiteHint();
    build();
  }
  function tryFill() {
    const t = q.value;
    if (!canFill || site || !t || /\s/.test(t) || q.selectionStart !== t.length || q.selectionEnd !== t.length) return;
    const low = t.toLowerCase();
    const hosts = new Map<string, number>();
    const add = (url: string, w: number) => { const h = host(url); if (h && /^https?:/.test(url)) hosts.set(h, (hosts.get(h) || 0) + w); };
    for (const h of sugHits) add(h.url || "", 1 + (h.visits || 0));
    for (const b of sugMarks) add(b.url || "", 5);
    for (const tb of allTabs()) add(tb.url || "", 3);
    let best: string | null = null, bestW = 0;
    for (const [h, w] of hosts) if (h.length > low.length && h.startsWith(low) && w > bestW) { best = h; bestW = w; }
    if (!best) return;
    typed = t;
    filled = t + best.slice(t.length);
    q.value = filled;
    q.setSelectionRange(t.length, filled.length);
  }

  // dsurf's own places and actions, offered when what you type matches.
  const COMMANDS: [string, string, string, string][] = [
    ["Agent Center", "robot", "open_agents", "agents running finished scheduled"],
    ["Ask the agent", "sparkle", "toggle_agent", "agent ai chat assistant"],
    ["Research a topic (Work)", "tree-structure", "open_work", "work research canvas"],
    ["Tasks", "list-checks", "open_tasks", "todo tasks list week"],
    ["Notes", "note-pencil", "open_notes", "notes write markdown"],
    ["Calendar", "calendar-blank", "open_calendar", "calendar meetings events agenda schedule ics outlook google"],
    ["Library: history, downloads, bookmarks", "books", "open_library", "library history downloads bookmarks"],
    ["Settings", "gear-six", "open_settings", "settings preferences options"],
    ["Extensions", "puzzle-piece", "open_settings_extensions", "extensions chrome web store add-ons"],
    ["Reopen closed tab", "arrow-counter-clockwise", "reopen_closed_tab", "reopen closed restore undo"],
    ["New private window", "eye-slash", "new_private_window", "private incognito window"],
    ["New window", "app-window", "new_window", "window"],
  ];
  function openTabs(text: string): Json[] {
    if (!st.S || !text) return [];
    const ql = text.toLowerCase();
    const out = [];
    for (const t of allTabs()) {
      if (!t || !t.url || /^https:\/\/dsurf\.localhost/.test(t.url)) continue;
      if (`${t.title || ""} ${t.url}`.toLowerCase().includes(ql)) out.push(t);
    }
    return out.slice(0, 3);
  }
  function base(text: string): Item[] {
    if (site) return [{ icon: "magnifying-glass", text: text || site.name, sub: text ? `Search ${site.name}` : "Open the site", go: siteUrl(site, text), tag: "Enter" }];
    if (!text) return [];
    const rows: Item[] = [];
    const done = filled !== null && q.value === filled ? filled : null;
    if (done) rows.push({ icon: "globe-simple", text: done, sub: "Go to this address", go: done, tag: "Enter", key: "url:https://" + done.toLowerCase() + "/" });
    rows.push(looksLikeUrl(text) && !done
      ? { icon: "globe-simple", text, sub: "Go to this address", go: text, tag: done ? "" : "Enter" }
      : { icon: "magnifying-glass", text, sub: "Search the web", go: text, tag: done ? "" : "Enter" });
    // "yt cats": search the site the first word names.
    const m = text.match(/^(\S+)\s+(.+)$/);
    const named = m && siteMatch(m[1]);
    if (m && named) rows.push({ icon: "magnifying-glass", text: m[2], sub: `Search ${named.name}`, go: siteUrl(named, m[2]) });
    return rows;
  }
  // Two or more links pasted: open them all, here.
  let links: string[] = [];
  function openLinks(folder: boolean) {
    api("open_links", { urls: links, folder, start: true });
    links = [];
    q.value = "";
  }
  function onpaste(e: ClipboardEvent) {
    const found = site ? [] : linksIn(e.clipboardData?.getData("text/plain") || "");
    if (found.length < 2) return;
    e.preventDefault();
    clearFill();
    links = found;
    q.value = `${found.length} links`;
    q.select();
    sel = 0;
    updateSiteHint();
    build();
  }
  function build() {
    if (links.length) {
      show([
        { icon: "browsers", text: openText(links.length), sub: "Pasted links", tag: "Enter", run: () => openLinks(false) },
        { icon: "folder-open", text: "Open them in a new folder", sub: "Pasted links", run: () => openLinks(true) },
        ...links.slice(0, 8).map((u) => ({ url: u, text: host(u), sub: u.replace(/^https?:\/\/(www\.)?/, ""), go: u })),
      ]);
      return;
    }
    const text = sugQ;
    const ql = text.toLowerCase();
    const rows = base(text);
    if (site) {
      if (text && sugWebFor === text) for (const s of sugWeb.slice(0, 5)) rows.push({ icon: "magnifying-glass", text: s, sub: `Search ${site.name}`, go: siteUrl(site, s) });
      show(rows);
      return;
    }
    // The search engine's own suggestions, right under "Search the web".
    if (text && sugWebFor === text) for (const s of sugWeb.slice(0, 4)) rows.push({ icon: "magnifying-glass", text: s, sub: "Search", go: s });
    const seen = new Set<string>();
    for (const t of openTabs(text)) {
      seen.add(t.url);
      rows.push({ url: t.url, text: t.title || host(t.url), sub: host(t.url), tag: "Switch to tab", key: "tab:" + t.id, run: () => api("activate", { tab: t.id }) });
    }
    for (const b of sugMarks) {
      if (!b.url || seen.has(b.url)) continue;
      seen.add(b.url);
      rows.push({ url: b.url, text: b.title || host(b.url), sub: host(b.url), go: b.url, tag: "Bookmark", key: "url:" + b.url });
    }
    for (const h of sugHits) {
      if (!h.url || seen.has(h.url)) continue;
      seen.add(h.url);
      rows.push({ url: h.url, text: h.title || host(h.url), sub: h.url.replace(/^https?:\/\/(www\.)?/, ""), go: h.url, tag: text ? "" : "Recent", key: "url:" + h.url });
    }
    if (text.length >= 2) {
      for (const [label, ic, cmd, words] of COMMANDS) {
        if (!offered(st.S, cmd)) continue;
        if (`${label} ${words}`.toLowerCase().includes(ql)) rows.push({ icon: ic, text: label, sub: "dsurf", tag: "Open", key: "cmd:" + cmd, run: () => api(cmd, {}) });
      }
      if (aiOn(st.S)) rows.push({ icon: "sparkle", text: `Ask the agent: ${text}`, sub: "Answers with the page and the web", tag: "Ctrl+Enter", run: () => api("agent_ask", { text }) });
    }
    // Your habit for this input goes first (learned from your picks).
    const want = text ? habit(text) : null;
    const at = want ? rows.findIndex((r) => r.key === want) : -1;
    if (at > 0) { const [hit] = rows.splice(at, 1); rows.unshift({ ...hit, tag: "Top hit" }); }
    show(rows.slice(0, 10));
  }
  function show(rows: Item[]) {
    items = rows;
    if (sel >= items.length) sel = 0;
    queueMicrotask(syncKeys);
  }
  function ask() {
    clearTimeout(sugTimer);
    sugTimer = window.setTimeout(() => api("start_suggest", { text: sugQ }), sugQ ? 60 : 0);
  }
  function pick(it: Item) {
    if (it.key && !site) learn(rawValue(), it.key);
    if (it.run) { it.run(); show([]); } else go(it.go || "");
  }

  // While suggestions are open, dsurf leaves Ctrl+N / Ctrl+P to the field.
  let keysOn = false;
  function syncKeys() {
    const want = document.hasFocus() && document.activeElement === q && items.length > 0;
    if (want !== keysOn) { keysOn = want; api("float_keys", { on: want, from: "start" }); }
  }

  function oninput(e: Event) {
    links = [];
    clearFill();
    canFill = ((e as InputEvent).inputType || "").startsWith("insert");
    tryFill();
    updateSiteHint();
    sugQ = rawValue().trim();
    sel = 0;
    if (!sugQ) { sugHits = []; sugMarks = []; }
    build();
    ask();
  }
  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Tab" && !e.shiftKey && !e.ctrlKey && !e.altKey && siteCandidate()) { e.preventDefault(); setSite(siteCandidate()); return; }
    if (site && !q.value && (e.key === "Backspace" || e.key === "Escape")) { e.preventDefault(); e.stopPropagation(); setSite(null); return; }
    if ((e.key === "ArrowRight" || e.key === "End") && filled !== null && q.value === filled) { clearFill(); canFill = false; }
    // Ctrl+Enter: ask the agent about what was typed.
    if (e.key === "Enter" && (e.ctrlKey || e.metaKey) && q.value.trim() && !links.length && aiOn(st.S)) { e.preventDefault(); api("agent_ask", { text: q.value.trim() }); return; }
    if (!items.length) return;
    // Ctrl+N / Ctrl+P work as down / up too (Zen, Firefox).
    const nav = e.ctrlKey && !e.shiftKey && !e.altKey && (e.key === "n" || e.key === "p") ? (e.key === "n" ? "ArrowDown" : "ArrowUp") : e.key;
    if (nav === "ArrowDown" || nav === "ArrowUp") {
      e.preventDefault();
      sel = (sel + (nav === "ArrowDown" ? 1 : items.length - 1)) % items.length;
    } else if (e.key === "Escape") {
      e.stopPropagation();
      show([]);
    }
  }
  function onsubmit(e: SubmitEvent) {
    e.preventDefault();
    const it = items[sel];
    if (it) pick(it); else go(site ? siteUrl(site, q.value) : q.value);
  }

  onMount(() => {
    searchHooks.barMove = (step) => {
      if (!items.length) return;
      sel = (sel + step + items.length) % items.length;
    };
    searchHooks.webSuggest = (text, list) => {
      if (text !== rawValue().trim()) return; // typed on since
      sugWebFor = text;
      sugWeb = Array.isArray(list) ? list : [];
      build();
    };
    searchHooks.startSuggest = (text, hits, marks) => {
      if (text !== rawValue().trim()) return; // typed on since
      if (!text && document.activeElement !== q) return;
      sugQ = text;
      sugHits = (hits as Json[]) || [];
      sugMarks = (marks as Json[]) || [];
      if (filled === null) tryFill();
      updateSiteHint();
      build();
    };
    const blur = () => setTimeout(syncKeys, 0);
    const hide = () => { if (keysOn) { keysOn = false; api("float_keys", { on: false }); } };
    // The caret starts in the field, and comes back to it whenever the
    // page gets focus with nothing else focused.
    const focusQ = () => { if (!document.activeElement || document.activeElement === document.body) q.focus(); };
    setTimeout(() => q.focus(), 30);
    setTimeout(focusQ, 200);
    addEventListener("blur", blur);
    addEventListener("pagehide", hide);
    addEventListener("focus", focusQ);
    return () => { removeEventListener("blur", blur); removeEventListener("pagehide", hide); removeEventListener("focus", focusQ); };
  });
</script>

<form id="search" class="start-search" class:open={items.length > 0} autocomplete="off" role="search" style:--site={site ? site.color : null} {onsubmit}>
  <Icon name="magnifying-glass" cls="lg" />
  <span id="site-chip" class="site-chip" hidden={!site}>{site ? site.name : ""}</span>
  <input id="q" spellcheck="false" placeholder={site ? `Search ${site.name}` : "Search or enter an address"} aria-label="Search or enter address"
    bind:this={q} {oninput} {onpaste} {onkeydown}
    onfocus={() => { if (!q.value.trim()) { sugQ = ""; ask(); } }}
    onblur={() => { setTimeout(() => show([]), 120); setTimeout(syncKeys, 130); }} />
  <span id="site-hint" class="site-hint" hidden={!hint}><span>{hint ? `Search ${hint.name}` : ""}</span><kbd>Tab</kbd></span>
  <kbd>Enter</kbd>
  <div id="sugg" class="start-sugg" role="listbox" aria-label="Suggestions" hidden={!items.length}>
    {#each items as it, i (i)}
      <button type="button" class="sg" class:sel={i === sel} role="option" aria-selected={i === sel}
        onmousedown={(e) => { e.preventDefault(); pick(it); }} onmouseenter={() => (sel = i)}>
        {#if it.url}<Favicon url={it.url} />{:else}<Icon name={it.icon || "globe-simple"} cls="sm" />{/if}
        <span class="sg-body"><span class="t">{it.text}</span>{#if it.sub}<span class="sub">{it.sub}</span>{/if}</span>
        {#if it.tag}<span class="sg-tag">{it.tag}</span>{/if}
      </button>
    {/each}
  </div>
</form>
