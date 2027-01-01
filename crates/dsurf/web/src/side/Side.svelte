<script lang="ts">
  // dsurf sidebar. The browser pushes its state with dsurf.update(state)
  // (sd.S); commands go back through /api.
  import { onMount, tick } from "svelte";
  import Icon from "../lib/Icon.svelte";
  import Fav from "./Fav.svelte";
  import Glyph from "./Glyph.svelte";
  import Lists from "./Lists.svelte";
  import Menu from "./Menu.svelte";
  import ThemePanel from "./ThemePanel.svelte";
  import IconPanel from "./IconPanel.svelte";
  import CalCard from "./CalCard.svelte";
  import { api } from "../lib/bridge";
  import { percent, progress } from "../lib/download";
  import { droppedImage, droppedTitle, droppedUrl, outside } from "./drops";
  import { aiOn } from "../lib/ai";
  import { appMenu, ask, BAD, curSpace, domainOf, draggedTabs, hideMenu, hideToast, label, pickedMenu, pickedTabs, profileItems, profileOf, sd, showMenu, spaceTabs, splitMenu, tabMenu, unpick, wsMenu, type Json, type MenuItem } from "./state.svelte";
  // Pointer on the agent button: its panel loads before the click.
  let agentWarmed = false;
  function warmAgent() { if (!agentWarmed) { agentWarmed = true; api("agent_warm"); } }

  let lists = $state<HTMLDivElement>();
  const S = $derived(sd.S);
  const P = $derived((S && S.prefs) || {});
  const ai = $derived(aiOn(S));
  const nav = $derived(S && S.nav);
  const ws = $derived(curSpace(S));
  const wsProf = $derived(profileOf(ws));
  const loading = $derived(!!(nav && nav.loading));
  const hasPage = $derived(!!(nav && /^https?:|^file:/.test(nav.url || "")));
  const web = $derived(!!(nav && /^https?:/.test(nav.url || "")));
  const secure = $derived(!!(nav && /^https:/.test(nav.url || "")));
  const bookmarked = $derived(!!(nav && nav.bookmarked));
  const domain = $derived(!hasPage ? "Enter an address" : nav && nav.url && nav.url !== "about:blank"
    ? (P.domain_only === false && !nav.url.startsWith(location.origin + "/") ? nav.url.replace(/^https?:\/\//, "") : domainOf(nav.url))
    : "Search or enter address");
  const sh = $derived(S.shields);
  const blocked = $derived(nav ? nav.blocked : 0);
  const running = $derived((S.tasks || []).filter((t: Json) => t.status === "running" || t.status === "waiting").length);
  const working = $derived(S.dock === "work.html" || S.active_page === "work.html");
  const on = (page: string) => S.dock === page || S.active_page === page;
  // Notes about this page, then others about its site.
  const notes = $derived<Json[]>(S.page_notes || []);
  const notesHere = $derived(notes.filter((n) => n.here));
  function openPageNotes(e: MouseEvent) {
    if (notes.length === 1) { api("page_note", { name: notes[0].name }); return; }
    const r = (e.currentTarget as Element).getBoundingClientRect();
    const rows = (list: Json[]): MenuItem[] => list.map((n) => [n.title, () => api("page_note", { name: n.name }), "note-pencil"]);
    const rest = notes.filter((n) => !n.here);
    showMenu([
      ...(notesHere.length ? [{ head: "This page" }, ...rows(notesHere)] as MenuItem[] : []),
      ...(rest.length ? [{ head: "This site" }, ...rows(rest)] as MenuItem[] : []),
      "-", ["New note about this page", () => api("page_note"), "plus"],
    ], r.left, r.bottom + 4);
  }
  function openMarks(e: MouseEvent) {
    const r = (e.currentTarget as Element).getBoundingClientRect();
    showMenu([
      ["Go to the next one", () => api("highlight_next"), "arrow-down"],
      ["New note from them", () => api("highlights_note"), "note-pencil"],
      ["Remove all of this page", () => api("highlights_clear"), "trash"],
    ], r.left, r.bottom + 4);
  }
  const hasCal = typeof dsurfCal !== "undefined";
  // With no calendar yet, a slim "Add calendar" row (✕ hides it for good).
  let calHint = $state(localStorage.getItem("dsurf.calHint") !== "off");
  function hideCalHint(e: MouseEvent) {
    e.stopPropagation();
    calHint = false;
    localStorage.setItem("dsurf.calHint", "off");
  }

  // ---------------------------------------------------------- cards
  // Passwords: "Save login?" after a sign-in, else "Fill saved login".
  const pw = $derived(S.passwords || {});
  // A background task or Work helper waits for an OK: ask right here.
  const approval = $derived.by(() => {
    const ext = S.ext_approval;
    // A connected tool (dcode-ai…) asks before a risky step.
    if (ext) return { key: "ext|" + ext.why, task: ext.who, why: ext.why, n: "", ext: true, quiet: !!ext.quiet, t: null as Json };
    const waiting = (S.tasks || []).filter((t: Json) => t.approval);
    if (!waiting.length) return null;
    const t = waiting[0];
    return { key: t.id + "|" + t.approval, task: t.goal, why: t.approval, n: waiting.length > 1 ? `1 of ${waiting.length}` : "", ext: false, quiet: false, t };
  });
  const showApproval = $derived(!!approval && sd.answered !== approval.key);
  let approveYes = $state<HTMLButtonElement>();
  let lastApproval = "";
  $effect(() => {
    const a = approval;
    if (!a || a.key === lastApproval) return;
    lastApproval = a.key;
    if (a.ext && !a.quiet) tick().then(() => approveYes?.focus());
    if (S.compact && !S.peeking) api("peek");
  });
  function answer(args: Record<string, unknown> | null) {
    sd.answered = approval!.key;
    if (approval!.ext) api("agent_approve", { allow: !!args });
    else api("task_approve", { task: approval!.t.id, allow: !!args, ...(args || {}) });
  }

  // ---------------------------------------------------------- site panel
  let addressRow: HTMLDivElement;
  function openSitePanel() {
    if (sd.sitePanel !== null) { sd.sitePanel = null; return; }
    sd.sitePanel = addressRow.offsetTop + addressRow.offsetHeight + 6;
  }
  function siteMore(e: MouseEvent) {
    const r = (e.currentTarget as Element).getBoundingClientRect();
    showMenu([
      [S.route ? `Stop opening this site in ${S.route}` : "Always open this site in this space", () => api(S.route ? "unroute_site" : "route_site"), "path"],
      ["Copy link", () => api("copy_url"), "link-simple"],
      ["Zap an element", () => api("zap"), "cursor-click"],
      ["Forget saved login for this site", () => api("vault_forget"), "key"],
      ["Shields settings", () => api("open_settings", { pane: "privacy" }), "shield-check"],
    ], r.left, r.bottom + 4);
  }
  // Extensions: each one with a popup opens it; the rest say what they do.
  function extMenu(e: MouseEvent) {
    const r = (e.currentTarget as Element).getBoundingClientRect();
    showMenu([
      { head: "Extensions" },
      ...(S.extensions || []).map((x: Json) => [x.name, () => api("ext_popup", { id: x.id }), null,
        { img: x.icon || "", disabled: !x.enabled, kbd: !x.enabled ? "Off" : x.popup ? "" : "No popup" }]),
      "-",
      ["Manage extensions", () => api("open_settings", { pane: "extensions" }), "gear-six"],
    ], r.left, r.bottom + 4);
  }
  // The space header is the space switcher (one space shows at a time).
  function spaceSwitch(e: MouseEvent) {
    const r = (e.currentTarget as Element).getBoundingClientRect();
    const cur = ws;
    showMenu([
      ...S.workspaces.map((w: Json, i: number) => [w.name, () => api("switch_workspace", { workspace: w.id }), null,
        { glyph: w.icon, check: w.id === S.current, kbd: i < 9 ? `Ctrl+${i + 1}` : undefined }]),
      "-",
      ["New space…", () => ask("Space name", "Space", "new_workspace"), "plus"],
      ["Edit this space…", () => setTimeout(() => wsMenu(cur, r.left, r.bottom + 4), 0), "pencil-simple"],
    ], r.left, r.bottom + 4);
  }
  // Browse | Work: Work opens the canvas; Browse goes back to the last page.
  function browse() {
    if (S.dock === "work.html") { api("dock_close"); return; }
    if (S.active_page !== "work.html") return;
    const all = [...S.essentials, ...ws.pinned, ...(ws.folders || []).flatMap((f: Json) => f.tabs), ...ws.tabs];
    const i = all.findIndex((t) => t.id === S.active);
    const other = all[i - 1] || all[i + 1] || all.find((t) => t.id !== S.active);
    if (other) api("activate", { tab: other.id }); else api("new_tab");
  }

  // ---------------------------------------------------------- tab search
  let filterEl = $state<HTMLInputElement>();
  function openFilter() { sd.filterOpen = true; tick().then(() => { filterEl?.focus(); filterEl?.select(); }); }
  function closeFilter() { sd.filterOpen = false; sd.tabFilter = ""; }

  // ---------------------------------------------------------- find
  let findEl = $state<HTMLInputElement>();
  let findText = $state("");
  $effect(() => {
    if (!sd.findFocus) return;
    const go = () => { findEl?.focus(); findEl?.select(); };
    tick().then(go);
    // Again once the view has keyboard focus (Ctrl+F came from the page).
    setTimeout(go, 90);
  });
  const findSend = (next: boolean, forward = true) => api("find", { text: findText, next, forward });
  function closeFind() { sd.findOpen = false; api("find", { text: "" }); api("focus_content"); }

  // ---------------------------------------------------------- doorbell
  let doorProfile = $state("agent");
  let denyBtn = $state<HTMLButtonElement>();
  const doorOpts = $derived([["agent", "Separate agent window (safest)"], ["window", "My window (my logins)"], ["default", "Separate window, my logins"],
    ...((S && S.profiles) || []).map((p: Json) => [p.id, `${p.name} profile`])]);
  $effect(() => {
    if (!sd.doorbell) return;
    // Which logins the client gets (Settings › AI Agent keeps the choice).
    doorProfile = (S && S.prefs && S.prefs.agent_profile) || "agent";
    tick().then(() => denyBtn?.focus());
  });
  function answerDoorbell(allow: boolean, always = false) { sd.doorbell = null; api("doorbell_answer", { allow, always, profile: doorProfile }); }

  // ---------------------------------------------------------- shields count bump
  let countEl = $state<HTMLSpanElement>();
  let lastBlocked = 0;
  $effect(() => {
    const n = blocked;
    if (n > lastBlocked && countEl) { countEl.classList.remove("bump"); void countEl.offsetWidth; countEl.classList.add("bump"); }
    lastBlocked = n;
  });

  // ---------------------------------------------------------- page loading line
  // Grows while loading, sweeps to the end when done. Redirect hops (off and
  // on again within a moment) do not restart it.
  let loadBar: HTMLDivElement;
  let loadOffTimer = 0, loadOn = false;
  $effect(() => {
    const bar = loadBar;
    const i = bar.firstElementChild as HTMLElement | null;
    if (loading) {
      clearTimeout(loadOffTimer);
      loadOffTimer = 0;
      if (loadOn) return;
      loadOn = true;
      bar.classList.remove("done");
      if (i) { i.style.transform = ""; void i.offsetWidth; }
      bar.classList.add("on");
      return;
    }
    if (!loadOn || loadOffTimer) return;
    loadOffTimer = window.setTimeout(() => {
      loadOffTimer = 0;
      loadOn = false;
      if (i) {
        // Freeze the line where it is, then sweep it to the end.
        i.style.transform = getComputedStyle(i).transform;
        bar.classList.remove("on");
        void i.offsetWidth;
        bar.classList.add("done");
        i.style.transform = "";
      } else bar.classList.remove("on");
    }, 160);
  });

  // ---------------------------------------------------------- body classes
  // Compact sidebar: closing keeps the content until the glide has covered
  // it; opening uncovers it with a short fade.
  let edgeTimer = 0, edgeNow: boolean | null = null;
  $effect(() => {
    const b = document.body;
    const edge = !!(S.compact && !S.peeking);
    if (edge !== edgeNow) {
      const first = edgeNow === null;
      edgeNow = edge;
      clearTimeout(edgeTimer);
      if (edge) {
        if (first) b.classList.add("edge");
        else edgeTimer = window.setTimeout(() => b.classList.add("edge"), 200);
      } else if (b.classList.contains("edge")) {
        b.classList.remove("edge");
        b.classList.add("opening");
        edgeTimer = window.setTimeout(() => b.classList.remove("opening"), 300);
      }
    }
    // Floating over the page (compact mode): glass cannot blur the page
    // under it, so the sidebar turns a solid dark there.
    b.classList.toggle("floating", !!S.compact);
    b.classList.toggle("narrow", !!(S.prefs && S.prefs.sidebar_narrow) && !(S.compact && S.peeking));
    b.classList.toggle("right", !!S.sidebar_right);
    b.classList.toggle("private", !!S.private);
    b.classList.toggle("little", !!S.little);
    // The bookmarks bar carries the window buttons when it is on (it stays
    // over full-page panels too), so the sidebar drops its own then.
    b.classList.toggle("topbar", S.little || !S.prefs || S.prefs.bookmarks_bar !== false);
  });

  // ---------------------------------------------------------- resize
  // Drag the inner edge; the width follows live and is saved on release.
  let start: { x: number; w: number } | null = null;
  let pending = 0, raf = 0;
  let resizing = $state(false);
  const width = (e: PointerEvent) => {
    const dx = e.screenX - start!.x;
    return Math.round(Math.min(420, Math.max(200, start!.w + (S && S.sidebar_right ? -dx : dx))));
  };
  function rDown(e: PointerEvent) {
    if (e.button !== 0) return;
    e.preventDefault();
    start = { x: e.screenX, w: innerWidth };
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
    resizing = true;
    document.body.classList.add("resizing");
  }
  function rMove(e: PointerEvent) {
    if (!start) return;
    pending = width(e);
    if (!raf) raf = requestAnimationFrame(() => { raf = 0; api("sidebar_drag", { width: pending }); });
  }
  function rEnd(e: PointerEvent) {
    if (!start) return;
    const w = width(e);
    start = null;
    resizing = false;
    document.body.classList.remove("resizing");
    api("pref_set", { patch: { sidebar_width: w } });
  }

  // ---------------------------------------------------------- swipe
  // Two-finger horizontal swipe on the sidebar switches spaces (Zen-style).
  let swipe = 0, swipeAt = 0;
  function wheel(e: WheelEvent) {
    if (Math.abs(e.deltaX) <= Math.abs(e.deltaY)) return;
    const now = performance.now();
    if (now - swipeAt > 400) swipe = 0;
    swipeAt = now;
    swipe += e.deltaX;
    if (Math.abs(swipe) > 140) {
      api(swipe > 0 ? "next_workspace" : "prev_workspace");
      swipe = 0;
      swipeAt = now + 600; // one switch per gesture
    }
  }

  // ---------------------------------------------------------- document events
  function mousedown(e: MouseEvent) {
    const t = e.target as Element;
    if (!t.closest("#menu") && !t.closest("#submenu")) hideMenu();
    if (sd.tp && !t.closest("#theme-panel") && !t.closest("#menu")) sd.tp = null;
    if (sd.iconFor && !t.closest("#icon-panel") && !t.closest("#menu")) sd.iconFor = null;
    if (sd.sitePanel !== null && !t.closest("#shields-panel") && !t.closest("#shields") && !t.closest("#lock") && !t.closest("#menu")) sd.sitePanel = null;
  }
  // The tab in front shows a site served from this computer.
  const dev = $derived.by(() => { const t = S && spaceTabs().list.find((x: Json) => x.id === S.active); return t ? t.dev : null; });
  function devMenu(e: MouseEvent) {
    const r = (e.currentTarget as Element).getBoundingClientRect();
    const size = (d: string) => () => api("device_preview", { device: d });
    showMenu([
      ["Phone size", size("phone"), "phone-call"], ["Tablet size", size("tablet"), "frame-corners"], ["Normal size", size("off"), "monitor"], "-",
      ["Developer tools", () => api("devtools"), "code"],
      ["Local servers", () => api("servers_page"), "database"],
      ["Link this space to a code folder…", () => ask("Full path of the code folder", ws.project || "", "space_project", { workspace: ws.id }), "folder-simple"],
    ], r.left, r.bottom + 4);
  }
  const picked = $derived(pickedTabs());
  function keydown(e: KeyboardEvent) {
    const menuOpen = !!sd.menu;
    if (e.key === "Escape") { hideMenu("esc"); sd.iconFor = null; sd.sitePanel = null; sd.tp = null; if (!menuOpen) unpick(); }
    // Delete closes the picked tabs (Undo brings them back).
    const typing = (e.target as Element).closest?.("input, textarea, [contenteditable]");
    if (e.key === "Delete" && !typing && !menuOpen && picked.length) { api("tabs_close", { tabs: picked.map((t) => t.id) }); unpick(); }
  }
  let leaveTimer = 0;
  onMount(() => {
    const de = document.documentElement;
    const enter = () => { clearTimeout(leaveTimer); if (sd.S && sd.S.compact && !sd.S.peeking) api("peek"); };
    const leaveDoc = () => {
      const S = sd.S;
      if (!S || !S.compact || !S.peeking) return;
      clearTimeout(leaveTimer);
      leaveTimer = window.setTimeout(() => {
        const a = document.activeElement;
        const busy = (a && ["INPUT", "TEXTAREA"].includes(a.tagName)) || !!sd.menu;
        if (!busy) api("end_peek");
      }, 350);
    };
    // mouseenter on document is unreliable in some embedders.
    const move = () => { const S = sd.S; if (S && S.compact && !S.peeking && document.body.classList.contains("edge")) api("peek"); };
    document.addEventListener("mouseenter", enter);
    de.addEventListener("mouseleave", leaveDoc);
    document.addEventListener("mousemove", move, { passive: true });
    return () => { document.removeEventListener("mouseenter", enter); de.removeEventListener("mouseleave", leaveDoc); document.removeEventListener("mousemove", move); };
  });

  // Things dragged onto the sidebar from a page or from Explorer: files open
  // as tabs, a link opens as a tab (offered as a bookmark), an image is saved.
  function dragover(e: DragEvent) {
    if (!outside(e.dataTransfer!)) return;
    e.preventDefault();
    e.dataTransfer!.dropEffect = "copy";
    document.body.classList.add("drop-in");
  }
  function drop(e: DragEvent) {
    document.body.classList.remove("drop-in");
    const dt = e.dataTransfer!;
    if (!outside(dt)) return;
    e.preventDefault();
    const url = droppedUrl(dt);
    if (url) {
      const img = droppedImage(dt, url);
      if (img) api("drop_image", { url: img });
      else api("drop_link", { url, title: droppedTitle(dt) });
      return;
    }
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    const wv = (window as any).chrome && (window as any).chrome.webview;
    if (dt.files && dt.files.length && wv && wv.postMessageWithAdditionalObjects) wv.postMessageWithAdditionalObjects("dsurf-files", dt.files);
  }
  // A site's icon from its host name (globe if it has none).
  const siteSrc = (h: string) => `https://${String(h || "").replace(/^https?:\/\//, "").split("/")[0]}/favicon.ico`;
  let brokenSite = $state(new Set<string>());
</script>

<svelte:document onmousedown={mousedown} onkeydown={keydown} ondragover={dragover} ondragleave={(e) => { if (!e.relatedTarget) document.body.classList.remove("drop-in"); }} ondrop={drop} />

{#snippet site(h: string)}{#if brokenSite.has(h)}<Icon name="globe-simple" cls="sm" />{:else}<img alt="" src={siteSrc(h)} onerror={() => (brokenSite = new Set([...brokenSite, h]))} />{/if}{/snippet}
{#snippet qk(id: string, icon: string, text: string, title: string, cmd: string, page: string)}
  <button {id} class="qk" class:on={on(page)} class:live={id === "agents-btn" && running > 0} {title} onclick={() => api(cmd)}><Icon name={icon} /><span>{text}</span>{#if id === "agents-btn"}<span id="agents-badge" class="badge" hidden={!running}>{running}</span>{/if}</button>
{/snippet}

<div id="side" onwheel={wheel}>
  <div class="grain"></div>
  <div id="resizer" class:drag={resizing} role="separator" title="Drag to resize the sidebar · double-click to reset"
    onpointerdown={rDown} onpointermove={rMove} onpointerup={rEnd} onpointercancel={rEnd} ondblclick={() => api("pref_set", { patch: { sidebar_width: 264 } })}></div>
  <div id="titlebar" role="toolbar" tabindex="-1" ondblclick={(e) => { if (!(e.target as Element).closest("button")) api("window_maximize"); }}>
    <button id="compact" class="tb" class:on={!!S.compact} title="Compact mode (Ctrl+S)" aria-label="Compact mode" onclick={() => api("toggle_compact")}><Icon name="sidebar-simple" /></button>
    <button id="back" class="tb" title="Back (Alt+Left)" aria-label="Back" disabled={!(nav && nav.can_back)} onclick={() => api("back")}><Icon name="arrow-left" /></button>
    <button id="forward" class="tb" title="Forward (Alt+Right)" aria-label="Forward" disabled={!(nav && nav.can_forward)} onclick={() => api("forward")}><Icon name="arrow-right" /></button>
    <button id="reload" class="tb" title={loading ? "Stop" : "Reload (Ctrl+R)"} aria-label="Reload" onclick={() => api(loading ? "stop" : "reload")}>{#key loading}<span class="swap"><Icon name={loading ? "x" : "arrow-clockwise"} /></span>{/key}</button>
    <span class="grow drag"><span class="private-chip"><Icon name="eye-slash" cls="xs" />Private</span></span>
    <button id="split" class="tb" class:on={S.split.length > 0} title="Split view (Ctrl+Shift+S)" aria-label="Split view" onclick={(e) => splitMenu(e.currentTarget)}><Icon name="columns" /></button>
    <button id="little-expand" class="tb" title="Open in main window" aria-label="Open in main window" hidden={!S.little} onclick={() => api("little_expand")}><Icon name="corners-out" /></button>
    <button id="agent-toggle" class="tb" title="Agent (Ctrl+Shift+E)" aria-label="Agent" hidden={!ai} onpointerenter={warmAgent} onclick={() => api("toggle_agent")}><Icon name="sparkle" /><span id="agent-badge" class="badge" hidden={!S.inbox_unread}>{S.inbox_unread || 0}</span></button>
    <span class="wc-sep"></span>
    <button id="win-min" class="wc" title="Minimize" aria-label="Minimize" onclick={() => api("window_minimize")}><Icon name="minus" cls="sm" /></button>
    <button id="win-max" class="wc" title="Maximize" aria-label="Maximize" onclick={() => api("window_maximize")}><Icon name="square" cls="xs" /></button>
    <button id="win-close" class="wc close-win" title="Close window" aria-label="Close window" onclick={() => api("window_close")}><Icon name="x" cls="sm" /></button>
  </div>
  <div id="modes" class="seg" role="group" hidden={!ai || (S.prefs || {}).level === "simple"} aria-label="Browse or Work">
    <button id="mode-browse" aria-pressed={!working} title="Browse" onclick={browse}><Icon name="globe-simple" cls="sm" /><span>Browse</span></button>
    <button id="mode-work" aria-pressed={working} title="Work: describe an outcome, helpers do it on a canvas (Ctrl+Shift+J)" onclick={() => api("open_work")}><Icon name="briefcase" cls="sm" /><span>Work</span></button>
  </div>
  <div id="address-row" class:has-page={hasPage} bind:this={addressRow}>
    <button id="address" title={S.route ? `Search or enter address (Ctrl+L) · this site opens in ${S.route}` : "Search or enter address (Ctrl+L)"} aria-label="Address"
      onclick={(e) => { if ((e.target as Element).closest("#lock") && web) { e.stopPropagation(); openSitePanel(); return; } api("focus_address"); }}>
      <span id="lock" class:secure><Icon name={secure ? "lock-simple" : "magnifying-glass"} cls="sm" /></span><span id="domain">{domain}</span>
    </button>
    <button id="bookmark" class="addr-act" class:on={bookmarked} hidden={!web} title={bookmarked ? "Remove bookmark (Ctrl+D)" : "Bookmark this page (Ctrl+D)"} aria-label="Bookmark this page" onclick={() => api("bookmark_toggle")}><Icon name={bookmarked ? "star-fill" : "star"} cls="sm" /></button>
    <button id="share-btn" class="addr-act" hidden={!web} title="Share page" aria-label="Share page" onclick={() => api("share")}><Icon name="export" cls="sm" /></button>
    <button id="ext-btn" class="addr-shield" title="Extensions" aria-label="Extensions" aria-haspopup="menu" hidden={!(S.extensions && S.extensions.length)} onclick={extMenu}><Icon name="puzzle-piece" cls="sm" /></button>
    <button id="shields" class="addr-shield" class:off={sh.enabled && sh.mode === "off"} title="Shields" aria-label="Shields" hidden={!sh.enabled} onclick={openSitePanel}><Icon name={sh.enabled && sh.mode === "off" ? "shield-slash" : "shield-check"} cls="sm" /><span id="shields-count" bind:this={countEl}>{blocked ? (blocked > 99 ? "99+" : String(blocked)) : ""}</span></button>
    <div id="load-bar" bind:this={loadBar}><i></i></div>
  </div>
  {#if notes.length}
    <button id="page-notes" aria-haspopup={notes.length > 1 ? "menu" : undefined} aria-label={notesHere.length ? `Note about this page: ${notesHere[0].title}${notes.length > 1 ? `, and ${notes.length - 1} more` : ""}` : `${notes.length} ${notes.length === 1 ? "note" : "notes"} about this site`} class:here={!!notesHere.length} title={notesHere.length ? "You wrote a note about this page" : "You have notes about other pages of this site"} onclick={openPageNotes}>
      <Icon name="note-pencil" cls="sm" /><span>{notesHere.length ? notesHere[0].title : notes.length === 1 ? "1 note on this site" : `${notes.length} notes on this site`}</span>{#if notesHere.length && notes.length > 1}<span class="muted">+{notes.length - 1}</span>{/if}
    </button>
  {/if}
  {#if dev}
    <div id="dev-bar" class="here" role="toolbar" aria-label="Local site">
      {#if ai}<button class="dev-err" class:bad={dev.errors > 0} title={dev.errors ? "Send the errors to dcode-ai" : "No errors so far"} onclick={() => api("fix_errors")}><Icon name={dev.errors ? "warning" : "check-circle"} cls="sm" /><span>{dev.errors === 0 ? "No errors" : dev.errors === 1 ? "1 error" : `${dev.errors} errors`}</span></button>
      <button class="icon-btn" title="Fix this: click what is broken, dcode-ai gets it" aria-label="Fix this" onclick={() => api("fix_this")}><Icon name="crosshair" cls="sm" /></button>
      {:else}<span class="dev-err" class:bad={dev.errors > 0}>{dev.errors === 1 ? "1 error" : `${dev.errors} errors`}</span>{/if}
      <button class="icon-btn" title="Reload without cache (Ctrl+Shift+R)" aria-label="Reload without cache" onclick={() => api("hard_reload")}><Icon name="arrow-clockwise" cls="sm" /></button>
      <button class="icon-btn" title="More for this site" aria-label="More for this site" aria-haspopup="menu" onclick={devMenu}><Icon name="dots-three" cls="sm" /></button>
    </div>
  {/if}
  {#if S.split.length > 1 && !S.compact}
    <div id="split-bar" role="toolbar" aria-label="Pages side by side">
      {#each S.split as id (id)}
        {@const t = spaceTabs().list.find((x: Json) => x.id === id) || S.essentials.find((x: Json) => x.id === id)}
        {#if t}<div class="pane" class:active={id === S.active}>
          <button class="pane-name" title={t.url} onclick={() => sd.choose(id)}><Fav tab={t} /><span>{label(t)}</span></button>
          <button class="mini" title="Back" aria-label="Back" onclick={() => api("back", { tab: id })}><Icon name="arrow-left" cls="sm" /></button>
          <button class="mini" title="Reload" aria-label="Reload" onclick={() => api("reload", { tab: id })}><Icon name="arrow-clockwise" cls="sm" /></button>
          <button class="mini" title="Take out of the split" aria-label="Take out of the split" onclick={() => { const rest = S.split.filter((x: number) => x !== id); api(rest.length > 1 ? "split" : "unsplit", { tabs: rest }); }}><Icon name="x" cls="sm" /></button>
        </div>{/if}
      {/each}
    </div>
  {/if}
  {#if S.highlights}
    <button id="page-marks" class="here" aria-haspopup="menu" title="Text you highlighted on this page" onclick={openMarks}><Icon name="highlighter" cls="sm" /><span>{S.highlights === 1 ? "1 highlight" : `${S.highlights} highlights`}</span></button>
  {/if}
  <div id="find-bar" class="card" hidden={!sd.findOpen}>
    <Icon name="magnifying-glass" cls="sm muted-ic" />
    <input id="find" spellcheck="false" placeholder="Find in page" aria-label="Find in page" bind:value={findText} bind:this={findEl}
      oninput={() => findSend(false)} onkeydown={(e) => { if (e.key === "Enter") { findSend(true, !e.shiftKey); e.preventDefault(); } if (e.key === "Escape") closeFind(); }} />
    <button id="find-prev" class="mini" aria-label="Previous match" onclick={() => findSend(true, false)}><Icon name="caret-up" cls="sm" /></button>
    <button id="find-next" class="mini" aria-label="Next match" onclick={() => findSend(true, true)}><Icon name="caret-down" cls="sm" /></button>
    <button id="find-close" class="mini" aria-label="Close find" onclick={closeFind}><Icon name="x" cls="sm" /></button>
  </div>
  <div id="shields-panel" class="card pop" class:no-shields={!sh.enabled} hidden={sd.sitePanel === null} style:top={sd.sitePanel !== null ? sd.sitePanel + "px" : undefined}>
    <div class="site-acts">
      <button id="sa-bookmark" class:on={bookmarked} title="Bookmark this page (Ctrl+D)" onclick={() => api("bookmark_toggle")}><Icon name={bookmarked ? "star-fill" : "star"} /><span>Bookmark</span></button>
      <button id="sa-boost" title="Boost this site (Ctrl+Alt+B)" onclick={() => { sd.sitePanel = null; api("boost_site"); }}><Icon name="magic-wand" /><span>Boost</span></button>
      <button id="sa-shot" title="Save a screenshot of the page" onclick={() => { sd.sitePanel = null; api("screenshot"); }}><Icon name="camera" /><span>Screenshot</span></button>
      <button id="sa-note" title="Write a note about this page; it shows here when you come back" onclick={() => { sd.sitePanel = null; api("page_note"); }}><Icon name="note-pencil" /><span>Note</span></button>
      <button id="sa-share" title="Share page" onclick={() => { sd.sitePanel = null; api("share"); }}><Icon name="export" /><span>Share</span></button>
    </div>
    <div class="shields-only panel-title"><Icon name="shield-check" cls="accent-ic" /><span>Shields</span><span class="grow"></span><button id="shields-close" class="mini" aria-label="Close" onclick={() => (sd.sitePanel = null)}><Icon name="x" cls="sm" /></button></div>
    <div id="shields-host" class="host-line shields-only">{sh.enabled ? sh.host || "This page" : ""}</div>
    <div id="shields-modes" class="seg wide shields-only" role="radiogroup">
      {#each [["off", "Off", "No blocking on this site"], ["standard", "On", "Standard: block ads and trackers"], ["aggressive", "Strict", "Also first-party trackers"]] as [mode, text, title] (mode)}
        <!-- svelte-ignore a11y_role_supports_aria_props_implicit (kept for the plain page's CSS and readers) -->
        <button data-mode={mode} {title} aria-pressed={sh.mode === mode} aria-checked={sh.mode === mode} disabled={!sh.host} onclick={() => api("shields_site", { mode })}>{text}</button>
      {/each}
    </div>
    <div class="stat-row shields-only"><span class="big-num" id="shields-num">{sh.enabled ? String(blocked) : "0"}</span><span class="stat-txt"><span>blocked on this tab</span><span class="muted" id="shields-stats">{sh.enabled ? (sh.mode === "off" ? "Shields are off for this site" : `${sh.blocked_total} since start` + (sh.zapped ? ` · ${sh.zapped} zapped` : "")) : ""}</span></span></div>
    <div class="zap-row shields-only" id="zap-row"><button class="btn" id="zap-btn" title="Pick an element to hide on this site" onclick={() => api("zap")}><Icon name="cursor-click" cls="sm" />Zap element</button><button class="btn ghost" id="zap-clear" title="Show zapped elements again" disabled={!sh.zapped} onclick={() => api("shields_clear_zaps")}><Icon name="arrow-counter-clockwise" cls="sm" />Clear zapped</button></div>
    <div class="site-foot"><span id="site-sec" class="chip {secure ? 'secure' : web ? 'insecure' : ''}"><Icon name={secure ? "lock-simple" : "lock-simple-open"} cls="xs" />{secure ? "Secure connection" : web ? "Not secure" : "Browser page"}</span><span class="grow"></span><button id="site-more" class="mini" title="More for this site" onclick={siteMore}><Icon name="dots-three" cls="sm" /></button></div>
  </div>
  <div id="glance-card" class="card" hidden={!S.glance}>
    <div class="panel-title"><Icon name="eye" cls="accent-ic" />Glance preview</div>
    {#if S.glance}<div class="glance-page"><span id="glance-fav">{#key domainOf(S.glance.url)}{@render site(domainOf(S.glance.url))}{/key}</span><span id="glance-title">{S.glance.title || domainOf(S.glance.url)}</span></div>{/if}
    <div class="btns"><button class="btn primary" id="glance-open" onclick={() => api("glance_expand")}>Open as tab</button><button class="btn" id="glance-split" onclick={() => api("glance_split")}>Split</button><button class="btn ghost" id="glance-close" onclick={() => api("glance_close")}>Close</button></div>
  </div>
  <div id="welcome" class="card" hidden={!S.welcome}>
    <div class="panel-title"><Icon name="sparkle" cls="accent-ic" />Shortcuts to know <span class="grow"></span><button id="welcome-close" class="mini" title="Dismiss" aria-label="Dismiss" onclick={() => api("welcome_dismiss")}><Icon name="x" cls="sm" /></button></div>
    <dl class="keys">
      <dt>Commands</dt><dd><kbd>Ctrl+K</kbd></dd>
      {#if ai}<dt>Agent</dt><dd><kbd>Ctrl+Shift+E</kbd></dd>{/if}
      <dt>Split view</dt><dd><kbd>Ctrl+Shift+S</kbd></dd>
      <dt>Preview a link</dt><dd><kbd>Alt</kbd>+click</dd>
    </dl>
  </div>
  <div id="doorbell" class="card attention" hidden={!sd.doorbell} role="alertdialog">
    <div class="panel-title"><Icon name="robot" cls="accent-ic" />Allow automation?</div>
    <div id="doorbell-text">{#if sd.doorbell}{`"${sd.doorbell.client}" wants to control dsurf through MCP.` + (sd.doorbell.exe ? `\nProgram: ${sd.doorbell.exe}` : "\nProgram: unknown (cannot be always-allowed)") + `\nIt works in a separate agent window with its own cookies and cannot see your tabs.`}{/if}</div>
    <label class="doorbell-profile">Browse with <select id="doorbell-profile" class="input" bind:value={doorProfile}>{#each doorOpts as [v, t] (v)}<option value={v}>{t}</option>{/each}</select></label>
    <div class="btns"><button class="btn primary" id="doorbell-allow" onclick={() => answerDoorbell(true)}>Allow once</button><button class="btn" id="doorbell-always" hidden={!sd.doorbell?.exe} onclick={() => answerDoorbell(true, true)}>Always</button><button class="btn ghost" id="doorbell-deny" bind:this={denyBtn} onclick={() => answerDoorbell(false)}>Deny</button></div>
  </div>
  <div id="approve" class="card attention" hidden={!showApproval} role="alertdialog" aria-live="assertive">
    <div class="panel-title"><Icon name="hand-palm" cls="accent-ic" /><span>Needs your OK</span><span class="grow"></span><span class="muted" id="approve-n">{approval?.n ?? ""}</span></div>
    <div class="approve-task" id="approve-task">{approval?.task ?? ""}</div>
    <div class="approve-why" id="approve-why">{approval?.why ?? ""}</div>
    <div class="btns"><button class="btn primary" id="approve-yes" bind:this={approveYes} onclick={() => answer({})}>Allow</button><button class="btn" id="approve-always" title="Don't ask again for this kind of action" hidden={!approval || approval.ext || !approval.t.approval_always} onclick={() => answer({ always: true })}>Always allow</button><button class="btn" id="approve-no" onclick={() => answer(null)}>Deny</button><button class="btn ghost" id="approve-watch" title="Show the agent's tab" hidden={!approval || approval.ext} onclick={() => api("task_open", { task: approval!.t.id })}>Watch</button></div>
  </div>
  <div id="pw-card" class="card" hidden={!pw.offer && !pw.fill} role="dialog" aria-live="polite">
    <div class="panel-title"><Icon name="key" cls="accent-ic" /><span id="pw-title">{pw.offer ? (pw.offer.update ? "Update saved login?" : "Save login?") : "Saved login"}</span><span class="grow"></span><button class="icon-btn" id="pw-x" title="Not now" aria-label="Not now" onclick={() => api(pw.offer ? "pw_dismiss" : "pw_fill_dismiss")}><Icon name="x" cls="sm" /></button></div>
    <div class="approve-why" id="pw-text">{#if pw.offer}{#key pw.offer.site}{@render site(pw.offer.site)}{/key}{`${pw.offer.user || "Password"} on ${pw.offer.site}`}{:else if pw.fill}{#key pw.fill.site}{@render site(pw.fill.site)}{/key}{`${pw.fill.user || "Your login"} on ${pw.fill.site}`}{/if}</div>
    <div class="btns"><button class="btn primary" id="pw-yes" onclick={() => api(pw.offer ? "pw_save" : "pw_fill")}>{pw.offer ? (pw.offer.update ? "Update" : "Save") : "Fill"}</button><button class="btn ghost" id="pw-never" hidden={!pw.offer} onclick={() => api("pw_never")}>Never for this site</button></div>
  </div>
  <div id="media">
    {#each (S.media || []).slice(0, 2) as t (t.id)}
      {@const np = t.np && (t.np.title || t.np.artist) ? t.np : null}
      <div class="media-card" class:paused={!t.playing} role="button" tabindex="-1" onclick={() => api("media_focus", { tab: t.id })} onkeydown={() => {}}>
        {#if np && np.art}<img class="art" alt="" referrerpolicy="no-referrer" src={np.art} />{:else}<Fav tab={t} />{/if}
        <span class="t"><span class="tl">{np ? np.title || label(t) : label(t)}</span>{#if np && np.artist}<span class="ar">{np.artist}</span>{/if}</span>
        <span class="eq"><i></i><i></i><i></i></span>
        <button class="mini rate" title="Speed, also in picture-in-picture" aria-label="Playback speed" onclick={(e) => { e.stopPropagation(); const r = e.currentTarget.getBoundingClientRect(); showMenu([0.75, 1, 1.25, 1.5, 1.75, 2, 2.5].map((n) => [n + "×", () => api("media_rate", { tab: t.id, rate: n }), null, { check: (t.rate || 1) === n }] as MenuItem), r.left, r.top - 4); }}>{t.rate || 1}×</button>
        {#each [["arrow-counter-clockwise", "Back 10 seconds", () => api("media_seek", { tab: t.id, by: -10 })], [t.playing ? "pause" : "play", "Play / pause", () => api("media_toggle", { tab: t.id })], ["arrow-clockwise", "Forward 10 seconds", () => api("media_seek", { tab: t.id, by: 10 })], [t.muted ? "speaker-slash" : "speaker-high", t.muted ? "Unmute" : "Mute", () => api("media_mute", { tab: t.id })], ["arrow-square-out", "Go to tab", () => api("media_focus", { tab: t.id })]] as [ic, title, fn], i (i)}
          <button class="mini" title={title as string} aria-label={title as string} onclick={(e) => { e.stopPropagation(); (fn as () => void)(); }}><Icon name={ic as string} cls="sm" /></button>
        {/each}
      </div>
    {/each}
  </div>
  <div id="ws-title"><button id="ws-switch" title="Switch space" aria-label="Switch space" aria-haspopup="menu" onclick={spaceSwitch} oncontextmenu={(e) => { e.preventDefault(); wsMenu(ws, e.clientX, e.clientY); }}><span id="ws-icon"><Glyph v={ws.icon} /></span><span id="ws-name">{ws.name}</span><Icon name="caret-down" cls="xs" /></button><span class="grow"></span><span id="ws-profile" class="chip" title={wsProf ? `This space uses the “${wsProf.name}” profile (its own logins, cookies and history)` : ""}>{#if wsProf}<Glyph v={wsProf.icon} />{wsProf.name}{/if}</span><button id="tab-filter-btn" class="mini" title="Search tabs in this space" aria-label="Search tabs" onclick={() => (sd.filterOpen ? closeFilter() : openFilter())}><Icon name="magnifying-glass" cls="sm" /></button><button id="ws-new" class="mini" title="New tab (Ctrl+T)" aria-label="New tab" onclick={() => api("new_tab")}><Icon name="plus" cls="sm" /></button></div>
  <div id="tab-filter-row" hidden={!sd.filterOpen}><Icon name="magnifying-glass" cls="sm" /><input id="tab-filter" spellcheck="false" autocomplete="off" placeholder="Search tabs" aria-label="Search tabs" bind:value={sd.tabFilter} bind:this={filterEl}
    onkeydown={(e) => {
      if (e.key === "Escape") { e.preventDefault(); closeFilter(); }
      if (e.key === "Enter") {
        e.preventDefault();
        const first = lists?.querySelector(".tab[data-id]:not(.filtered)") as HTMLElement | null;
        if (first) { sd.choose(Number(first.dataset.id)); closeFilter(); }
      }
    }} /><button id="tab-filter-x" class="mini" aria-label="Clear" onclick={closeFilter}><Icon name="x" cls="sm" /></button></div>
  <Lists bind:lists />
  <div id="downloads">
    {#each S.downloads || [] as d (d.id)}
      {@const failed = d.state === "canceled" || d.state === "interrupted"}
      {@const inProg = d.state === "in_progress"}
      <div class="dl" class:failed class:done={!failed && d.state === "complete"}>
        <span class="dic"><Icon name={d.state === "complete" ? "check-circle" : failed ? "x-circle" : "download-simple"} cls="sm" /></span>
        <!-- A failed download can be tried again, or dropped from the list. -->
        <div class="grow"><div class="n" title={failed ? `${d.url || d.path}\nDownload ${d.state}. Retry to try again.` : d.path}>{d.name || "download"}</div>{#if inProg}{@const pct = percent(d)}<div class="how">{progress(d)}</div><div class="bar" class:unknown={pct === null}><i style:width={pct === null ? "30%" : `${pct}%`}></i></div>{/if}</div>
        {#if failed}
          <button class="mini" title="Retry" aria-label="Retry" onclick={(e) => { e.stopPropagation(); api("download_retry", { id: d.id }); }}><Icon name="arrow-clockwise" cls="sm" /></button><button class="mini" title="Remove from the list" aria-label="Remove from the list" onclick={(e) => { e.stopPropagation(); api("download_remove", { id: d.id }); }}><Icon name="x" cls="sm" /></button>
        {:else}
          {#if inProg}<button class="mini" title={d.paused ? "Resume" : "Pause"} aria-label={d.paused ? "Resume" : "Pause"} onclick={(e) => { e.stopPropagation(); api(d.paused ? "download_resume" : "download_pause", { id: d.id }); }}><Icon name={d.paused ? "play" : "pause"} cls="sm" /></button>{/if}
          <button class="mini" title={inProg ? "Cancel" : "Show in folder"} aria-label={inProg ? "Cancel" : "Show in folder"} onclick={(e) => { e.stopPropagation(); api(inProg ? "download_cancel" : "download_show", { id: d.id }); }}><Icon name={inProg ? "x" : "folder-open"} cls="sm" /></button>
        {/if}
      </div>
    {/each}
  </div>
  {#if sd.tp}<ThemePanel />{/if}
  {#if sd.iconFor}{#key sd.iconFor}<IconPanel />{/key}{/if}
  <section id="cal-card" hidden={!sd.cals.length || !hasCal} aria-label="Today's calendar">{#if sd.cals.length && hasCal}<CalCard />{/if}</section>
  {#if hasCal && !sd.cals.length && calHint && !sd.S?.private}
    <div id="cal-hint"><button class="add" title="Show today's meetings here (Outlook, Google or iCloud calendar link)" onclick={() => api("open_calendar")}><Icon name="calendar-blank" cls="sm" /><span>Add calendar</span></button><button class="x" title="Hide" aria-label="Hide" onclick={hideCalHint}><Icon name="x" cls="sm" /></button></div>
  {/if}
  <nav id="quick" class:three={!ai} aria-label={ai ? "Agents, tasks, notes and library" : "Tasks, notes and library"}>
    {#if ai && (S.prefs || {}).level !== "simple"}{@render qk("agents-btn", "robot", "Agents", "Agent Center: running, finished and scheduled agents", "open_agents", "agents.html")}{/if}
    {#if (S.prefs || {}).level !== "simple"}{@render qk("tasks-btn", "check-square", "Tasks", "Tasks", "open_tasks", "tasks.html")}{/if}
    {@render qk("notes-btn", "notepad", "Notes", "Notes (Ctrl+Alt+N)", "open_notes", "notes.html")}
    {@render qk("library-btn", "books", "Library", "Library: history, bookmarks, downloads (Alt+Shift+L)", "open_library", "library.html")}
  </nav>
  <div id="bottom">
    <button id="profile-btn" class="icon-btn" title={wsProf ? `Profile: ${wsProf.name} (this space's logins, cookies and history)` : "Profile: Default · click to change this space's profile"} aria-label="Profile"
      onclick={(e) => { const r = e.currentTarget.getBoundingClientRect(); showMenu(profileItems(ws), r.left, r.top - 4); }}>{#if wsProf}<Glyph v={wsProf.icon} />{:else}<Icon name="user-circle" />{/if}</button>
    <div id="essentials">
      {#each S.essentials as t (t.id)}
        <button class="ess" class:active={t.id === S.active} class:asleep={t.lifecycle === "discarded"} class:frozen={t.lifecycle === "frozen"} class:loading={!!t.loading} title={label(t)} onclick={() => sd.choose(t.id)} oncontextmenu={(e) => { e.preventDefault(); tabMenu(t, "essential", e.clientX, e.clientY); }}><Fav tab={t} />{#if t.call}<span class="incall" title="In a call, or using your microphone or camera" role="img" aria-label="In a call"><Icon name="phone-call" cls="sm" /></span>{/if}</button>
      {/each}
    </div>
    <div id="workspaces">
      {#each S.workspaces as w (w.id)}
        {@const wp = profileOf(w)}
        <button class="ws" class:current={w.id === S.current} title={w.name + (wp ? ` · profile ${wp.name}` : "")}
          onclick={() => api("switch_workspace", { workspace: w.id })} oncontextmenu={(e) => { e.preventDefault(); wsMenu(w, e.clientX, e.clientY); }}
          ondragover={(e) => { e.preventDefault(); e.currentTarget.classList.add("drop"); }} ondragleave={(e) => e.currentTarget.classList.remove("drop")}
          ondrop={(e) => { e.preventDefault(); e.currentTarget.classList.remove("drop"); const ids = draggedTabs(e.dataTransfer!); if (ids.length > 1) { api("tabs_move", { tabs: ids, workspace: w.id }); unpick(); } else if (ids.length) api("move_to_workspace", { tab: ids[0], workspace: w.id }); }}
        ><Glyph v={w.icon} />{#if w.closed}<span class="ws-lock"><Icon name="lock-simple" cls="xs" /></span>{/if}{#if wp}<span class="pdot" style:background={wp.color}></span>{/if}</button>
      {/each}
    </div>
    <span class="grow"></span>
    <button id="settings-btn" class="icon-btn" title="Settings (Ctrl+,)" aria-label="Settings" onclick={() => api("open_settings")}><Icon name="gear-six" /></button>
    <button id="add-ws" class="icon-btn" title="New space" aria-label="New space" hidden onclick={() => ask("Space name", "Space", "new_workspace")}><Icon name="plus" /></button>
    <button id="app-btn" class="icon-btn" title="Menu" aria-label="Menu" onclick={(e) => appMenu(e.currentTarget)}><Icon name="dots-three" /></button>
  </div>
  {#if sd.menu}<Menu menu={sd.menu} />{/if}
  <!-- Always there: screen readers miss a region that appears with its text. -->
  {#if picked.length}
    <div id="picked" role="toolbar" aria-label="Picked tabs">
      <span class="grow">{picked.length} tabs</span>
      <button class="icon-btn" title="Put in a new folder" aria-label="Put in a new folder" onclick={() => { ask(`Folder for ${picked.length} tabs`, "Folder", "tabs_folder", { tabs: picked.map((t) => t.id) }); unpick(); }}><Icon name="folder-simple" cls="sm" /></button>
      <button class="icon-btn" title="Close them (Delete)" aria-label="Close them" onclick={() => { api("tabs_close", { tabs: picked.map((t) => t.id) }); unpick(); }}><Icon name="x" cls="sm" /></button>
      <button class="icon-btn" title="More" aria-label="More" aria-haspopup="menu" onclick={(e) => { const r = e.currentTarget.getBoundingClientRect(); pickedMenu(r.left, r.top - 4); }}><Icon name="dots-three" cls="sm" /></button>
      <button class="btn" title="Esc" onclick={unpick}>Done</button>
    </div>
  {/if}
  <div class="sr-only" role="status" aria-live="polite">{sd.toast ? sd.toast.msg : ""}</div>
  {#if sd.toast}
    {@const tt = sd.toast}
    {#key tt.n}
      <div id="toast" class:out={sd.toastOut}><Icon name={tt.action ? "info" : BAD.test(tt.msg) ? "warning" : /remov|forgot|clear|cancel/i.test(tt.msg) ? "info" : "check-circle"} cls="sm" /><span>{tt.msg}</span>
        <!-- One or two buttons; `args` go with the command. -->
        {#each [tt.action, tt.action && tt.action.alt] as a, i (i)}{#if a && a.cmd}<button class="toast-act" class:alt={i > 0} onclick={() => { api(a.cmd, a.args || {}); hideToast(); }}>{a.label || "Open"}</button>{/if}{/each}
      </div>
    {/key}
  {/if}
</div>
{#if sd.preview}<div class="tab-preview" class:on={sd.previewOn} style:top="{sd.preview.top}px"><img src={sd.preview.src} alt="" /><div class="pt">{sd.preview.title}</div><div class="pd">{sd.preview.host}</div></div>{/if}
