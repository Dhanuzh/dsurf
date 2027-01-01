// The command bar's state and the logic that fills its list. The field is a
// plain <input> (bar.q) handled directly, as inline completion needs exact
// control of its value and selection; the list is rendered from bar.items.
import { api } from "../lib/bridge";
import { aiOn, offered } from "../lib/ai";
import { linksIn, openText } from "../lib/links";
import { ASK, COMMANDS, CMD_ICON, QUICK, SETTINGS, calc, looksLikeUrl, score, wordMatch } from "./data";

// eslint-disable-next-line @typescript-eslint/no-explicit-any
export type Json = any;
export type Item = {
  group: string; text: string; sub?: string; icon?: string; kbd?: string; action?: string; host?: string;
  fav?: { url: string; favicon: string }; at?: number[]; key?: string; rank?: number; quick?: boolean; run: (alt?: boolean) => void;
};

class Bar {
  /** url | new | command | ask | history | keys | bookmarks | switch | share */
  mode = $state("url");
  items = $state.raw<Item[]>([]);
  sel = $state(0);
  /** Typing a search: no group headings (Zen). */
  plain = $state(false);
  /** Typed words, for bold matches. */
  words = $state.raw<string[]>([]);
  site = $state.raw<DsurfSite | null>(null);
  /** "Search YouTube" next to the field when Tab would search a site. */
  hint = $state("");
  icon = $state("magnifying-glass");
  placeholder = $state("");
  secret = $state(false);
  /** bar | switch | share: which part of the card shows. */
  view = $state("bar");
  cards = $state.raw<Json[] | null>(null);
  swSel = $state(0);
  share = $state.raw<Json>(null);
  /** Bumped so the card's height is reported again. */
  laid = $state(0);
  q!: HTMLInputElement;
}
export const bar = new Bar();

let S: Json = null;
/** Links pasted into the field (two or more): what to do with them. */
let links: string[] = [];
let ask: Json = null; // {label, cmd, args, secret} in ask mode
let historyHits: Json[] = [];
/** Open pages whose text holds the query (switch to them by content). */
let textHits = new Set<string>();
let bookmarkHits: Json[] = [];
// Saved tabs (a whole set or one page of it) and notes about pages.
let setHits: Json[] = [];
let noteHits: Json[] = [];
let bmFolder: Json = null;
let historyFor: string | null = null;
let historyTimer = 0;
let webHits: string[] = [], webFor = "";
let keyList: Json[] = [];

function allTabs(): [Json, Json][] {
  if (!S) return [];
  const out: [Json, Json][] = S.essentials.map((t: Json) => [t, null]);
  for (const w of S.workspaces) {
    for (const t of [...w.pinned, ...(w.folders || []).flatMap((f: Json) => f.tabs || []), ...w.tabs]) out.push([t, w]);
  }
  return out;
}

// ------------------------------------------------------------ site search
// The site Tab would search now: the typed word (before any completion) or
// the completed address.
function siteCandidate(): DsurfSite | null {
  if (bar.site || (bar.mode !== "url" && bar.mode !== "new" && bar.mode !== "command")) return null;
  const v = bar.q.value;
  if (!v || v.startsWith(">")) return null;
  return siteMatch(rawValue()) || siteMatch(v);
}
function enterSite(s: DsurfSite) {
  bar.site = s;
  clearFill();
  bar.q.value = "";
  showSite();
  bar.sel = 0;
  build();
}
function leaveSite() {
  bar.site = null;
  showSite();
  build();
}
function showSite() {
  if (bar.site) bar.placeholder = `Search ${bar.site.name}`;
  else if (bar.mode === "url" || bar.mode === "new") bar.placeholder = bar.mode === "new" ? "New tab: search or enter address" : "Search, enter address, or Tab for commands";
  else if (bar.mode === "command") bar.placeholder = "Type a command";
  updateSiteHint();
}
function updateSiteHint() {
  const s = siteCandidate();
  bar.hint = s ? `Search ${s.name}` : "";
}

// ------------------------------------------------------- inline completion
// Typing the start of a site you use completes its address in the field
// (selected, so typing on replaces it). Right arrow or End keeps it.
let typed: string | null = null, filled: string | null = null;
let canFill = false;
function rawValue(): string {
  const v = bar.q.value;
  return filled !== null && v === filled ? (typed as string) : v;
}
function clearFill() { typed = filled = null; }
function fillHosts() {
  const hosts = new Map<string, number>();
  const add = (url: string, w: number) => {
    try {
      const u = new URL(url);
      if (!/^https?:$/.test(u.protocol)) return;
      const h = u.hostname.replace(/^www\./, "");
      hosts.set(h, (hosts.get(h) || 0) + w);
    } catch { /* not a URL */ }
  };
  for (const h of historyHits) add(h.url, 1 + (h.visits || 0));
  for (const b of bookmarkHits) add(b.url, 5);
  for (const [t] of allTabs()) add(t.url, 3);
  return hosts;
}
function tryFill() {
  const q = bar.q;
  const t = q.value;
  if (!canFill || bar.site || (bar.mode !== "url" && bar.mode !== "new") || !t || /[\s>%*^]/.test(t[0]) || /\s/.test(t)
    || q.selectionStart !== t.length || q.selectionEnd !== t.length) return;
  const low = t.toLowerCase();
  let best: string | null = null, bestW = 0;
  for (const [h, w] of fillHosts()) {
    if (h.length > low.length && h.startsWith(low) && w > bestW) { best = h; bestW = w; }
  }
  if (!best) return;
  typed = t;
  filled = t + best.slice(t.length) + "/";
  q.value = filled;
  q.setSelectionRange(t.length, filled.length);
}

function requestHistory(q: string) {
  clearTimeout(historyTimer);
  // Settings › Search: no history suggestions while typing (Ctrl+H still works).
  const saved_only = bar.mode !== "history" && !!S && !!S.prefs && S.prefs.search_suggestions === false;
  historyTimer = window.setTimeout(() => api("history_search", saved_only ? { text: q, saved_only } : { text: q }), 80);
}
// "claude.ai/new" for a row: the address without scheme and www.
const shortUrl = (u: string) => (u || "").replace(/^https?:\/\/(www\.)?/, "").replace(/\/$/, "");
const noWww = (u: string) => u.replace(/^https?:\/\/(www\.)?/, "");
const bareHost = (v: string) => v.trim().toLowerCase().replace(/^https?:\/\//, "").replace(/^www\./, "").replace(/\/$/, "");
function loadJson<T>(k: string, d: T): T { try { return JSON.parse(localStorage.getItem(k) as string) || d; } catch { return d; } }

function setItems(out: Item[]) {
  bar.items = out;
  bar.sel = Math.min(bar.sel, Math.max(0, out.length - 1));
}

export function build(): void {
  bar.words = [];
  bar.plain = false;
  const mode = bar.mode;
  if (mode === "bookmarks") {
    const q = bar.q.value.trim().toLowerCase();
    const list: Json[] = bmFolder ? bmFolder.items : [];
    setItems(list
      .filter((b) => !q || (b.title || "").toLowerCase().includes(q) || (b.url || "").toLowerCase().includes(q))
      .slice(0, 200)
      .flatMap((b): Item[] => [b.folder
        ? { group: bmFolder.title, text: b.title, icon: "folder-simple", run: () => api("bookmark_folder", { id: b.id }) }
        : { group: bmFolder.title, text: b.title || b.url, sub: noWww(b.url), fav: { url: b.url, favicon: "" }, run: (alt) => go(b.url, alt) },
        // Saved for reading without internet.
        ...(b.offline ? [{ group: bmFolder.title, text: `Read offline: ${b.title || b.url}`, icon: "books", run: () => api("article_open", { url: b.url }) }] : [])]));
    return;
  }
  if (mode === "keys") {
    const q = bar.q.value.trim().toLowerCase();
    setItems(keyList
      .filter((k) => !q || `${k.label} ${k.combo}`.toLowerCase().includes(q))
      .map((k) => ({ group: "Keyboard shortcuts", text: k.label, kbd: k.combo, icon: "keyboard", run: () => runCommand(k.command) })));
    return;
  }
  if (mode === "history") {
    setItems(historyHits.map((h) => ({ group: "History", text: h.title || h.url, sub: noWww(h.url), fav: { url: h.url, favicon: "" }, run: (alt) => go(h.url, alt) })));
    return;
  }
  if (mode === "ask") {
    bar.items = [{ group: ask.label, text: ask.secret ? "Enter to save (hidden)" : `Enter to confirm: ${bar.q.value || "(empty)"}`, icon: "check",
      run: () => { const v = bar.q.value; bar.q.value = ""; api(ask.cmd, { ...ask.args, text: v }); if (ask.cmd !== "vault_ask_password") close(); } }];
    bar.sel = 0;
    return;
  }
  if (links.length) {
    const open = (folder: boolean) => () => { api("open_links", { urls: links, folder }); close(false); };
    setItems([
      { group: "Pasted links", text: openText(links.length), icon: "browsers", run: open(false) },
      { group: "Pasted links", text: "Open them in a new folder", icon: "folder-open", run: open(true) },
      ...links.slice(0, 30).map((u): Item => ({ group: "One of them", text: shortUrl(u), fav: { url: u, favicon: "" }, run: (alt) => go(u, alt) })),
    ]);
    return;
  }
  const raw = rawValue();
  const commandMode = mode === "command" || raw.startsWith(">");
  // One-letter filters, as in Firefox and Zen: % tabs, * bookmarks, ^ history.
  const only = !commandMode && /^[%*^]/.test(raw) ? raw[0] : "";
  const q = (commandMode && raw.startsWith(">") ? raw.slice(1) : only ? raw.slice(1) : raw).trim();
  bar.words = q.toLowerCase().split(/\s+/).filter(Boolean);
  bar.plain = !!q && !commandMode && !bar.site;
  const out: Item[] = [];
  const site = bar.site as (DsurfSite & { url: string; domains: string[] }) | null;
  if (site) {
    out.push({ group: site.name, text: q ? `Search ${site.name} for "${q}"` : `Open ${site.name}`, icon: "magnifying-glass",
      run: (alt) => go(siteUrl(site, q), alt) });
    if (q && webFor === q) {
      for (const s of webHits.slice(0, 5)) out.push({ group: site.name, text: s, icon: "magnifying-glass", run: (alt) => go(siteUrl(site, s), alt) });
    }
    if (q && historyFor === q) {
      for (const h of historyHits.filter((x) => site.domains.concat(new URL(site.url).hostname.replace(/^www\./, "")).includes(bareHost(new URL(x.url).hostname)))) {
        out.push({ group: "History", text: h.title || h.url, sub: noWww(h.url), fav: { url: h.url, favicon: "" },
          key: "url:" + h.url, run: (alt) => go(h.url, alt) });
      }
    }
    setItems(out.slice(0, 40));
    return;
  }
  const sum = !commandMode && !only && q ? calc(q) : null;
  if (sum !== null) {
    out.push({ group: "Calculator", text: `= ${sum}`, sub: "Enter copies the result", icon: "equals",
      run: () => { api("copy_text", { text: sum }); close(false); } });
  }
  if (!commandMode && !only && q) {
    const done = filled !== null && bar.q.value === filled ? filled : null;
    if (done) {
      const h = done.replace(/\/$/, "").toLowerCase();
      // The site's own name: the title of its home page, if visited.
      const known = historyHits.find((x) => { try { const u = new URL(x.url); return u.hostname.replace(/^www\./, "") === h && u.pathname === "/"; } catch { return false; } });
      const title = known && known.title ? known.title.split(/ [-–—|·] /).pop() : "";
      out.push({ group: "Go", text: title || h, host: title ? h : "", fav: { url: "https://" + h + "/", favicon: "" }, key: "url:https://" + h + "/",
        run: (alt) => go(done, alt) });
    } else if (looksLikeUrl(q)) out.push({ group: "Go", text: q, icon: "globe-simple", run: (alt) => go(q, alt) });
    out.push({ group: "Go", text: `Search for "${q}"`, icon: "magnifying-glass", run: (alt) => go(q, alt) });
    // "yt cats": search the site the first word names.
    const m = q.match(/^(\S+)\s+(.+)$/);
    const named = m && siteMatch(m[1]);
    if (m && named) out.push({ group: "Go", text: `Search ${named.name} for "${m[2]}"`, icon: "magnifying-glass", run: (alt) => go(siteUrl(named, m[2]), alt) });
    if (q.length > 2 && aiOn(S)) {
      out.push({ group: "Go", text: `Ask the agent: ${q}`, icon: "sparkle", sub: "about this page", kbd: "Ctrl+Enter",
        run: () => { api("agent_ask", { text: q }); close(false); } });
    }
  }
  if (!q && !only && mode !== "new" && !commandMode) {
    for (const [name, cmd, iconName, kbd] of QUICK) {
      if (!offered(S, cmd)) continue;
      out.push({ group: "Quick actions", text: name, icon: iconName, kbd, quick: true, key: "cmd:" + cmd, run: () => runCommand(cmd) });
    }
  }
  if (!commandMode && (!only || only === "%")) {
    const tabs: Item[] = [];
    for (const [t] of allTabs()) {
      if (!q && t.id === S.active) continue;
      const m = score(t.title || "", q);
      const inUrl = q && (t.url || "").toLowerCase().includes(q.toLowerCase());
      const clear = m.s && (!q || (t.title || "").toLowerCase().includes(q.toLowerCase()) || wordMatch(t.title || "", q));
      const inText = !!q && historyFor === q && textHits.has(t.url);
      if (clear || inUrl || inText) {
        tabs.push({ group: "Switch to tab", text: t.title || t.url, host: shortUrl(t.url), action: "Switch to Tab", fav: t, key: "tab:" + t.id,
          sub: !clear && !inUrl ? "Text on the page" : undefined,
          rank: m.s + (inUrl ? 4 : 0) + (inText && !clear && !inUrl ? 1 : 0), run: () => api("activate", { tab: t.id }) });
      }
    }
    if (q) tabs.sort((a, b) => b.rank! - a.rank!);
    out.push(...tabs.slice(0, only ? 40 : q ? 6 : 12));
  }
  if (!commandMode && !only && q && webFor === q) {
    for (const s of webHits.slice(0, 5)) out.push({ group: "Suggestions", text: s, icon: "magnifying-glass", run: (alt) => go(s, alt) });
  }
  if (!commandMode && (!only || only === "*" || only === "^") && q && historyFor === q) {
    if (only !== "^") {
      for (const b of bookmarkHits) {
        out.push({ group: "Bookmarks", text: b.title || b.url, host: shortUrl(b.url), action: "Bookmark", fav: { url: b.url, favicon: "" },
          key: "url:" + b.url, run: (alt) => go(b.url, alt) });
      }
    }
    if (only !== "*") {
      const marked = new Set(only ? [] : bookmarkHits.map((b) => b.url));
      for (const h of historyHits.filter((x) => !marked.has(x.url))) {
        out.push({ group: "History", text: h.title || h.url, host: shortUrl(h.url), fav: { url: h.url, favicon: "" },
          key: "url:" + h.url, run: (alt) => go(h.url, alt) });
      }
    }
  }
  if (!commandMode && !only && q && historyFor === q) {
    for (const s of setHits) {
      out.push(s.url
        ? { group: "Saved tabs", text: s.title || s.url, host: shortUrl(s.url), action: `In “${s.name}”`, fav: { url: s.url, favicon: "" }, key: "url:" + s.url, run: (alt) => go(s.url, alt) }
        : { group: "Saved tabs", text: s.name, host: s.n === 1 ? "1 page" : `${s.n} pages`, action: "Open all", icon: "browsers", key: "set-of-tabs:" + s.id,
          run: () => { api("tabset_open", { id: s.id }); close(false); } });
    }
    for (const n of noteHits) {
      out.push({ group: "Page notes", text: n.title, host: n.name === n.title ? "" : n.name, action: "Open note", icon: "note-pencil", key: "note:" + n.name,
        run: () => { api("page_note", { name: n.name }); close(false); } });
    }
  }
  if (only) {
    if (!q && only !== "%") out.push({ group: only === "*" ? "Bookmarks" : "History", text: "Type to search", icon: "magnifying-glass", run: () => {} });
  } else {
    if (!commandMode && q.length > 1) {
      for (const w of S.workspaces) {
        if (w.id === S.current) continue;
        const m = score(w.name, q);
        if (m.s) out.push({ group: "Spaces", text: `Go to ${w.name}`, at: m.at.map((k) => k + 6), icon: "squares-four", key: "ws:" + w.id,
          run: () => { api("switch_workspace", { workspace: w.id }); close(false); } });
      }
    }
    const cmds: Item[] = [];
    const recent: string[] = !q && (commandMode || mode === "new") ? loadJson("dsurf.bar.recent", []) : [];
    for (const cmd of recent) {
      if (!offered(S, cmd)) continue;
      const c = COMMANDS.find((x) => x[1] === cmd);
      if (c) cmds.push({ group: "Recent", text: c[0], kbd: c[2], at: [], icon: CMD_ICON[cmd] || "command", key: "cmd:" + cmd, run: () => runCommand(cmd) });
    }
    for (const [name, cmd, kbd] of COMMANDS) {
      if (!offered(S, cmd)) continue;
      if (!q) {
        if ((commandMode || mode === "new") && !QUICK.some((x) => x[1] === cmd) && !recent.includes(cmd)) {
          cmds.push({ group: "Commands", text: name, kbd, at: [], icon: CMD_ICON[cmd] || "command", rank: 0, key: "cmd:" + cmd, run: () => runCommand(cmd) });
        }
        continue;
      }
      const m = score(name, q);
      // While typing a search, only clear matches (each word starts a word
      // of the command); the command list (Tab, >) matches loosely.
      if (m.s && (commandMode || wordMatch(name, q))) {
        cmds.push({ group: "Commands", text: name, kbd, at: m.at, icon: CMD_ICON[cmd] || "command", rank: m.s, key: "cmd:" + cmd, run: () => runCommand(cmd) });
      }
    }
    if (q) cmds.sort((a, b) => b.rank! - a.rank!);
    out.push(...(commandMode || !q ? cmds : cmds.slice(0, 6)));
    if (q && q.length > 1) {
      const sets: Item[] = [];
      for (const [pane, icon, name, words] of SETTINGS) {
        const m = score(name, q);
        const w = wordMatch(words, q);
        if ((m.s && wordMatch(name, q)) || w) sets.push({ group: "Settings", text: name, at: m.at, sub: w && !m.s ? q : "", icon, rank: m.s + (w ? 5 : 0), key: "set:" + pane,
          run: () => { close(false); api("open_settings", { pane }); } });
      }
      sets.sort((a, b) => b.rank! - a.rank!);
      out.push(...sets.slice(0, 4));
    }
  }
  // Your habit for this input goes first.
  const want = q && !only ? habit(raw) : null;
  const at = want ? out.findIndex((x) => x.key === want) : -1;
  if (at > 0) {
    const [hit] = out.splice(at, 1);
    out.unshift({ ...hit, group: "Top hit" });
  }
  setItems(out.slice(0, 40));
}

function go(text: string, newTab?: boolean) {
  api("navigate", { text, new_tab: newTab || bar.mode === "new" || !S || S.active == null });
  close(false);
}

function setMode(name: string) { bar.icon = name; }

function showHistory() {
  bar.mode = "history";
  bar.q.value = "";
  bar.placeholder = "Search history";
  setMode("clock-counter-clockwise");
  api("history_recent");
}
function runCommand(cmd: string) {
  if (cmd === "import_browser") { close(false); api("open_settings", { pane: "import" }); return; }
  if (cmd === "show_history") { showHistory(); return; }
  if (ASK[cmd]) {
    const [label, value] = ASK[cmd];
    open("ask", { label, value, cmd, args: {} });
    return;
  }
  close(false);
  api(cmd);
}

export function pick(i: number, alt: boolean): void {
  const it = bar.items[i];
  if (!it) return;
  picked = true;
  kept = null;
  const raw = rawValue().replace(/^[>%*^]/, "");
  if (it.key && !bar.site && bar.mode !== "history" && bar.mode !== "bookmarks" && bar.mode !== "keys") learn(raw, it.key);
  if (it.key && it.key.startsWith("cmd:")) noteRecent(it.key.slice(4));
  it.run(alt);
}

// Closed without picking anything: the text waits 45 s for you (Zen).
let kept: { text: string; site: DsurfSite | null; at: number } | null = null, picked = false;
export function keep(): void {
  if ((bar.mode === "url" || bar.mode === "new") && !picked && !links.length && bar.q.value.trim()) kept = { text: bar.q.value, site: bar.site, at: Date.now() };
}
// Open and close motion (the bar's own window on Windows 11; see float.css).
let closing = 0;
function barCard(): HTMLElement | null {
  return document.documentElement.hasAttribute("data-pop") ? document.getElementById("bar") : null;
}
function animateIn(): void {
  clearTimeout(closing);
  const el = barCard();
  if (!el) return;
  el.classList.remove("in", "out");
  void el.offsetWidth; // restart the animation
  el.classList.add("in");
}
export function close(toContent = true): void {
  keep();
  const el = barCard();
  const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
  if (!el || still) {
    api("float_close", { focus_content: toContent });
    return;
  }
  clearTimeout(closing);
  el.classList.remove("in");
  el.classList.add("out");
  closing = window.setTimeout(() => {
    el.classList.remove("out");
    api("float_close", { focus_content: toContent });
  }, 80);
}

// ------------------------------------------------------------ the field
export function onPaste(e: ClipboardEvent): void {
  if (bar.site || (bar.mode !== "url" && bar.mode !== "new" && bar.mode !== "command")) return;
  const found = linksIn(e.clipboardData?.getData("text/plain") || "");
  if (found.length < 2) return;
  e.preventDefault();
  clearFill();
  links = found;
  bar.q.value = `${found.length} links`;
  bar.q.select();
  bar.sel = 0;
  updateSiteHint();
  build();
}
export function onInput(e: Event): void {
  links = [];
  bar.sel = 0;
  // Typing on (not deleting) may complete a site address.
  clearFill();
  canFill = ((e as InputEvent).inputType || "").startsWith("insert");
  tryFill();
  const raw = rawValue().trim().replace(/^[*^%]\s*/, "");
  const m = bar.mode;
  if (m === "history" || (m !== "command" && m !== "ask" && m !== "bookmarks" && raw && !raw.startsWith(">"))) requestHistory(raw);
  updateSiteHint();
  build();
}
export function onKey(e: KeyboardEvent): void {
  const m = bar.mode;
  const searching = m === "url" || m === "new" || m === "command";
  const last = bar.items.length - 1;
  if (e.key === "Tab" && searching && !e.ctrlKey && !e.altKey && !e.metaKey) {
    e.preventDefault();
    const s = !e.shiftKey && siteCandidate();
    if (s) { enterSite(s); return; }
    if (!e.shiftKey && !bar.q.value && !bar.site && m !== "command") {
      // Tab on an empty bar lists the commands (Zen).
      bar.mode = "command";
      setMode("command");
      bar.placeholder = "Type a command";
      bar.sel = 0;
      build();
      return;
    }
    bar.sel = e.shiftKey ? Math.max(bar.sel - 1, 0) : Math.min(bar.sel + 1, last);
    return;
  }
  if (e.key === "Backspace" && bar.site && !bar.q.value) { e.preventDefault(); leaveSite(); return; }
  if ((e.key === "ArrowRight" || e.key === "End") && filled !== null && bar.q.value === filled) {
    // Keep the completed address as typed text.
    clearFill();
    canFill = false;
    setTimeout(() => { updateSiteHint(); build(); }, 0);
  }
  if (e.ctrlKey && !e.shiftKey && !e.altKey && (e.key === "n" || e.key === "p")) {
    // Ctrl+N / Ctrl+P move down / up (Zen, Firefox, Emacs).
    e.preventDefault();
    bar.sel = e.key === "n" ? Math.min(bar.sel + 1, last) : Math.max(bar.sel - 1, 0);
    return;
  }
  if (e.key === "ArrowDown") { bar.sel = Math.min(bar.sel + 1, last); e.preventDefault(); }
  else if (e.key === "ArrowUp") { bar.sel = Math.max(bar.sel - 1, 0); e.preventDefault(); }
  else if (e.key === "Enter" && (e.ctrlKey || e.metaKey) && m !== "ask" && !links.length && aiOn(S) && bar.q.value.trim() && !bar.q.value.startsWith(">")) {
    e.preventDefault();
    api("agent_ask", { text: bar.q.value.trim() });
    close(false);
  } else if (e.key === "Enter") {
    e.preventDefault();
    const raw = rawValue().trim();
    const done = filled !== null && bar.q.value === filled ? filled : null;
    // Typed text wins over the highlighted row unless the user moved to it.
    const first = bar.items[0];
    if (raw && !bar.site && !/^[>%*^]/.test(raw) && m !== "command" && m !== "ask" && bar.sel === 0 && first && first.group === "Go") go(done || raw, e.altKey);
    else pick(bar.sel, e.altKey);
  } else if (e.key === "Escape") {
    e.preventDefault();
    if (bar.site) leaveSite();
    else close();
  }
}

// ------------------------------------------------------------ from dsurf
function open(m: string, text?: Json) {
  animateIn();
  links = [];
  bar.mode = m;
  bar.site = null;
  picked = false;
  const back = (m === "url" || m === "new") && !text && kept && Date.now() - kept.at < 45000 ? kept : null;
  if (back) { text = back.text; bar.site = back.site; }
  clearFill();
  canFill = false;
  showSite();
  bar.share = null;
  bar.view = m === "share" ? "share" : "bar";
  if (m === "share") return;
  if (m === "ask") {
    ask = text;
    text = ask.value || "";
  }
  bar.secret = m === "ask" && !!ask.secret;
  bar.q.type = bar.secret ? "password" : "text";
  setMode(m === "command" ? "command" : m === "new" ? "plus" : m === "ask" ? "pencil-simple" : "magnifying-glass");
  bar.placeholder = m === "ask" ? ask.label : m === "command" ? "Type a command" : m === "new" ? "New tab: search or enter address" : "Search, enter address, or Tab for commands";
  bar.q.value = text || "";
  if (back) { showSite(); requestHistory(text.trim()); }
  bar.sel = 0;
  build();
  bar.q.focus();
  // Text handed over from the Start page keeps being typed; a page URL
  // is selected so typing replaces it.
  if (m === "new" && text) bar.q.setSelectionRange(text.length, text.length);
  else bar.q.select();
}

export const bridge = {
  // Ctrl+N / Ctrl+P (dsurf takes the keys from WebView2 and sends them here).
  barMove(step: number) {
    if (bar.mode === "switch" || bar.mode === "share" || !bar.items.length) return;
    bar.sel = Math.max(0, Math.min(bar.sel + step, bar.items.length - 1));
  },
  update(state: Json) {
    if (typeof dsurfTheme !== "undefined") dsurfTheme.apply(state);
    S = state;
    setOwnSites(S.prefs && S.prefs.site_searches);
    build();
  },
  showHistory() { runCommand("show_history"); },
  webSuggest(q: string, list: Json) {
    if (q !== rawValue().trim()) return; // stale
    webFor = q;
    webHits = Array.isArray(list) ? list : [];
    build();
  },
  // Ctrl+Tab: cards of the tabs by recent use; dsurf moves the selection
  // and switches when Ctrl is let go.
  switcher(cards: Json[], i: number) {
    bar.mode = "switch";
    bar.view = "switch";
    bar.share = null;
    bar.cards = cards;
    bar.swSel = i;
  },
  switcherSel(i: number) { bar.swSel = i; },
  keySheet(list: Json) {
    keyList = Array.isArray(list) ? list : [];
    bar.mode = "keys";
    setMode("keyboard");
    bar.q.value = "";
    bar.placeholder = "Search shortcuts";
    bar.sel = 0;
    build();
    bar.q.focus();
  },
  historyResults(q: string, list: Json, marks: Json, textUrls?: Json, saved?: Json) {
    const now = rawValue().trim().replace(/^[*^%]\s*/, "");
    if (bar.mode !== "history" && q !== now) return; // stale
    historyFor = q;
    historyHits = Array.isArray(list) ? list : [];
    bookmarkHits = Array.isArray(marks) ? marks : [];
    textHits = new Set(Array.isArray(textUrls) ? textUrls : []);
    setHits = (saved && saved.sets) || [];
    noteHits = (saved && saved.notes) || [];
    if (filled === null) tryFill();
    updateSiteHint();
    build();
  },
  shareSheet(d: Json) {
    if (!d) { bar.share = null; bar.view = "bar"; return; }
    bar.mode = "share";
    bar.view = "share";
    bar.share = d;
  },
  bookmarkFolder(d: Json) {
    bmFolder = d;
    bar.mode = "bookmarks";
    setMode("bookmarks-simple");
    bar.q.value = "";
    bar.placeholder = `Search in ${d.title}`;
    bar.sel = 0;
    build();
    bar.q.focus();
  },
  open,
};
