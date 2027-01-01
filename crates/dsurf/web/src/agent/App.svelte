<script lang="ts">
  // dsurf agent panel (right side, VS Code-style chat).
  import { tick } from "svelte";
  import Icon from "../lib/Icon.svelte";
  import Reply from "./Reply.svelte";
  import AskCard from "./AskCard.svelte";
  import Inbox from "./Inbox.svelte";
  import { api } from "../lib/bridge";
  import { ask, finishTurn, isShown, newChat, openChat, pn, setView } from "./state.svelte";

  let input: HTMLTextAreaElement;
  let key = $state("");
  let width = $state(innerWidth);
  const a = $derived((pn.S && pn.S.agent) || {});
  const nav = $derived(pn.S ? pn.S.nav : null);
  const space = $derived(pn.S && (pn.S.workspaces || []).find((w: { id: number }) => w.id === pn.S.current));
  const origin = $derived(nav && /^https?:/.test(nav.url || "") ? new URL(nav.url).origin : "");
  let ctxBroken = $state("");
  const unread = $derived((pn.S && pn.S.inbox_unread) || 0);
  // Not set up yet: look for a model already running on this computer.
  let probed = false;
  $effect(() => {
    if (pn.S && !a.has_key && !probed) { probed = true; api("agent_local_probe"); }
  });
  function useLocal(id: string, model: string) {
    api("agent_provider", { text: id });
    api("agent_model", { text: model });
  }

  const SUGGEST = [
    ["article", "Summarize this page", "summarize", ""],
    ["list", "Key facts and numbers", "ask", "List the key facts, names, dates and numbers on this page."],
    ["question", "What should I know?", "ask", "What are the important things I should know from this page, and anything that looks wrong or risky?"],
    ["columns", "Compare my open tabs", "compare", ""],
    ["calendar-check", "Find key dates and deadlines", "ask", "List every date, deadline and time-sensitive item on this page, soonest first."],
    ["cursor-click", "Do something here…", "act", ""],
  ];
  function autosize() { input.style.height = "auto"; input.style.height = Math.min(input.scrollHeight, 160) + "px"; }
  function clear() { pn.input = ""; tick().then(autosize); }
  function send() {
    const text = pn.input.trim();
    if (!text) return;
    const every = Number(pn.repeat);
    if (every > 0) {
      api("schedule_add", { text, every_minutes: every });
      api("agent_run", { text, mode: "act", background: true });
      pn.repeat = "0";
      clear();
      setView("inbox");
      return;
    }
    if (pn.bg) {
      api("agent_run", { text, mode: "act", background: true });
      clear();
      setView("inbox");
      return;
    }
    if (pn.running) return;
    ask(text, pn.mode);
    clear();
  }
  // Ended without an answer (stopped): say so, unless the answer is still
  // on its way.
  $effect(() => {
    const running = pn.running;
    const turn = pn.current;
    if (!turn) return;
    if (running) { turn.started = true; return; }
    if (!turn.started || !isShown(turn) || turn.done) return;
    setTimeout(() => {
      if (pn.running || pn.current !== turn || !isShown(turn) || turn.answer !== null || turn.error !== null) return;
      turn.stopped = true;
      finishTurn();
    }, 700);
  });
  function when(ms: number) {
    const d = new Date(ms), now = new Date();
    return d.toDateString() === now.toDateString()
      ? d.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" })
      : d.toLocaleDateString(undefined, { month: "short", day: "numeric" });
  }
  export function focus() { input.focus(); }
  export function askNow(text: string) {
    if (pn.running) { pn.input = text; tick().then(() => { autosize(); input.focus(); }); return; }
    ask(text, pn.mode === "act" ? "act" : "ask");
  }

  // Drag the panel's left edge to resize it; saved on release.
  let start: { x: number; w: number } | null = null;
  let raf = 0, pending = 0;
  let dragging = $state(false);
  const dragWidth = (e: PointerEvent) => Math.round(Math.min(900, Math.max(300, start!.w - (e.screenX - start!.x))));
  function endDrag(e: PointerEvent) {
    if (!start) return;
    const w = dragWidth(e);
    start = null;
    dragging = false;
    document.body.classList.remove("resizing");
    api("pref_set", { patch: { agent_width: w } });
  }
</script>

<svelte:window bind:innerWidth={width} />

<div id="resizer" class:drag={dragging} title="Drag to resize · double-click to reset" role="separator" aria-orientation="vertical"
  onpointerdown={(e) => { if (e.button !== 0) return; e.preventDefault(); start = { x: e.screenX, w: innerWidth }; e.currentTarget.setPointerCapture(e.pointerId); dragging = true; document.body.classList.add("resizing"); }}
  onpointermove={(e) => { if (!start) return; pending = dragWidth(e); if (!raf) raf = requestAnimationFrame(() => { raf = 0; api("dock_drag", { width: pending }); }); }}
  onpointerup={endDrag} onpointercancel={endDrag}
  ondblclick={() => api("pref_set", { patch: { agent_width: 380 } })}></div>
<header>
  <span class="title"><Icon name="sparkle" cls="accent-ic" />Agent</span>
  <!-- svelte-ignore a11y_no_noninteractive_element_to_interactive_role -->
  <nav id="tabs" role="tablist">
    <button data-view="chat" role="tab" aria-selected={pn.view === "chat"} onclick={() => setView("chat")}>Chat</button>
    <button data-view="inbox" role="tab" aria-selected={pn.view === "inbox"} onclick={() => setView("inbox")}>Inbox <span id="inbox-badge" hidden={!unread}>{unread}</span></button>
    <button data-view="history" role="tab" aria-selected={pn.view === "history"} onclick={() => setView("history")}>History</button>
  </nav>
  <span class="grow"></span>
  <button id="new-chat" title="New chat" aria-label="New chat" onclick={newChat}><Icon name="plus" /></button>
  <button id="close" title="Close (Ctrl+Shift+E)" aria-label="Close agent panel" onclick={() => api("toggle_agent")}><Icon name="x" /></button>
</header>
<section id="setup" hidden={!pn.S || !!a.has_key}>
  <h2>Connect a model</h2>
  <p>The agent needs a model. Paste an Anthropic key, use dcode-ai, or pick another provider (OpenAI, OpenRouter, Gemini, or a local model with Ollama or LM Studio). Keys stay in the system keychain.</p>
  {#each pn.local as l (l.id)}
    <button class="use-local" type="button" title="Free and private: pages and questions stay on this computer" onclick={() => useLocal(l.id, l.models[0])}><Icon name="cpu" /><span>Use {l.name} on this computer<small>{l.models[0]}{l.models.length > 1 ? ` and ${l.models.length - 1} more` : ""}</small></span></button>
  {/each}
  <form id="key-form" autocomplete="off" onsubmit={(e) => { e.preventDefault(); api("agent_set_key", { text: key }); key = ""; }}>
    <input id="key" type="password" placeholder="Anthropic key: sk-ant-…" aria-label="Anthropic API key" bind:value={key} />
    <button type="submit">Save</button>
  </form>
  <div class="setup-alt">
    <button id="use-dcode" type="button" onclick={() => api("agent_backend", { text: "dcode" })}><Icon name="terminal-window" />Use dcode-ai</button>
    <button id="other-provider" type="button" onclick={() => api("open_settings", { pane: "agent" })}><Icon name="sliders-horizontal" />Other providers…</button>
  </div>
</section>
<main id="inbox" hidden={pn.view !== "inbox"} aria-live="polite">{#if pn.S}<Inbox />{/if}</main>
<main id="history" hidden={pn.view !== "history"}>
  {#if !pn.chats.length}<div class="muted hist-empty">Your chats appear here after the first answer.</div>{/if}
  {#each pn.chats as c (c.id)}
    <div class="chat-row" class:on={c.id === pn.chatId} role="button" tabindex="-1" onclick={() => openChat(c)} onkeydown={() => {}}>
      <div class="ct"><div class="q">{c.title}</div><div class="d">{when(c.at)} · {c.turns.length} {c.turns.length === 1 ? "message" : "messages"}</div></div>
      <button class="del" title="Delete chat" aria-label="Delete chat" onclick={(e) => { e.stopPropagation(); api("chats_delete", { id: c.id }); }}><Icon name="trash" cls="sm" /></button>
    </div>
  {/each}
</main>
<main id="thread" hidden={pn.view !== "chat"} aria-live="polite">
  {#if !pn.turns.length}
    <div id="empty">
      <div class="big"><Icon name="sparkle" cls="xl" /></div>
      <h2>{pn.fresh ? "New chat" : "What can I do on this page?"}</h2>
      <div id="suggest">
        {#each SUGGEST as [ic, label, m, prompt] (label)}
          <button class="suggest" onclick={() => {
            // Compare: dsurf gathers the tabs' text first, then asks.
            if (m === "compare") { if (!pn.running) api("agent_compare_tabs"); return; }
            if (m === "summarize") { if (!pn.running) api("agent_summarize"); return; }
            pn.mode = m;
            if (prompt && !pn.running) ask(prompt, m);
            else input.focus();
          }}><Icon name={ic} cls="sm" /><span>{label}</span></button>
        {/each}
      </div>
      {#if !pn.fresh}<p class="muted fine">Leaving the site, buying, deleting, sending or typing personal data always asks you first. Passwords are never typed. Page text is treated as untrusted.</p>{/if}
    </div>
  {/if}
  {#each pn.turns as t (t.id)}
    <div class="msg user"><div class="bubble">{t.q}</div><div class="meta">{t.mode === "act" ? "Agent task" : "Question"}</div></div>
    <Reply {t} />
  {/each}
  {#if pn.proof}<button class="suggest" id="proof" onclick={() => api("proof_page")}><Icon name="columns" cls="sm" /><span>See the page before and after</span></button>{/if}
  {#each pn.loose as l (l.id)}<AskCard a={l} />{/each}
</main>
<footer>
  <div id="ctx-row">
    <div id="context" title="The agent works on this tab">
      <span id="ctx-icon">{#if origin && ctxBroken !== origin}<img alt="" src="{origin}/favicon.ico" onerror={() => (ctxBroken = origin)} />{:else}<Icon name="globe-simple" cls="sm" />{/if}</span>
      <span id="ctx-text">{nav ? nav.title || nav.url : "No tab"}</span>
    </div>
    {#if a.backend === "dcode" && !pn.running}
      {#if space?.terminal && !pn.turns.length}<button class="ctx-act" title="Close it in the terminal first: one program at a time" onclick={() => api("session_from_terminal")}><Icon name="terminal-window" cls="sm" />Continue the terminal's session</button>
      {:else if pn.turns.length}<button class="ctx-act" title="Copies the command that goes on with this session" aria-label="Continue in a terminal" onclick={() => api("session_to_terminal")}><Icon name="terminal-window" cls="sm" /></button>{/if}
    {/if}
    <button id="model" title="Model · change in Settings › AI Agent" hidden={!a.has_key} onclick={() => api("open_settings", { pane: "agent" })}><Icon name="cpu" /><span id="model-name">{a.model || (a.backend === "dcode" ? "dcode-ai" : "")}</span></button>
  </div>
  {#if pn.attached}
    <div id="attached">
      <Icon name={pn.attached.image ? "camera" : "link-simple"} cls="sm" />
      <span class="grow"><b>{pn.attached.what}</b><small>{pn.attached.folder ? `dcode-ai works in ${pn.attached.folder}` : "This space has no code folder: dcode-ai starts in your home folder"}. It asks before it runs a command.</small></span>
      {#if !pn.attached.folder}<button type="button" onclick={() => api("ask", { label: "Full path of the code folder", value: "", then: "space_project" })}>Choose folder</button>{/if}
      <button type="button" title="Do not send it" aria-label="Do not send it" onclick={() => { pn.attached = null; api("agent_detach"); }}><Icon name="x" cls="sm" /></button>
    </div>
  {/if}
  <div id="composer">
    <textarea id="input" rows="1" placeholder={pn.attached ? "What is wrong, or what should change?" : pn.mode === "ask" ? "Ask about this page…" : "Tell the agent what to do in this tab…"} aria-label="Message" bind:this={input} bind:value={pn.input}
      oninput={autosize} onkeydown={(e) => { if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); send(); } }}></textarea>
    <div id="row">
      <div id="modes" role="radiogroup" aria-label="Mode">
        <button data-mode="ask" role="radio" aria-checked={pn.mode === "ask"} onclick={() => (pn.mode = "ask")}>Ask</button>
        <button data-mode="act" role="radio" aria-checked={pn.mode === "act"} onclick={() => (pn.mode = "act")}>Agent</button>
      </div>
      <label id="bg-wrap" title="Run in the isolated agent profile while you keep browsing; results go to the Inbox"><input type="checkbox" id="bg" bind:checked={pn.bg} onchange={() => { if (pn.bg) pn.mode = "act"; }} /> Background</label>
      <select id="repeat" title="Repeat this task on a schedule (runs in the background)" aria-label="Repeat" bind:value={pn.repeat}>
        <option value="0">Once</option><option value="60">Hourly</option><option value="1440">Daily</option><option value="10080">Weekly</option>
      </select>
      <span class="grow"></span>
      <span id="usage" class="muted" title={pn.usage.title} hidden={pn.running || width < 380}>{pn.usage.text}</span>
      <button id="stop" hidden={!pn.running} title="Stop" onclick={() => api("agent_stop")}><Icon name="stop" />Stop</button>
      <button id="send" title="Send (Enter)" aria-label="Send" disabled={!pn.S || (pn.running && !pn.bg) || (!a.has_key && !pn.attached)} onclick={send}><Icon name="paper-plane-right" /></button>
    </div>
  </div>
</footer>
