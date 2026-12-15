<script lang="ts">
  // The agent's side of a turn: steps, the answer (with source cards and
  // actions) or an error, the live line, and any approvals or questions.
  import Icon from "../lib/Icon.svelte";
  import Markdown from "../lib/Markdown.svelte";
  import AskCard from "./AskCard.svelte";
  import { api } from "../lib/bridge";
  import { ask, pn, type Turn } from "./state.svelte";

  let { t }: { t: Turn } = $props();

  // Links in an answer, shown as small cards under it.
  const sources = $derived.by(() => {
    if (!t.answer) return [];
    const seen = new Set<string>();
    const out: { href: string; origin: string; host: string; name: string }[] = [];
    const re = /\[([^\]]{1,120})\]\((https?:\/\/[^\s)]+)\)|(https?:\/\/[^\s)<>\]]+)/g;
    let m;
    while ((m = re.exec(t.answer)) && out.length < 4) {
      const url = (m[2] || m[3] || "").replace(/[.,;:]+$/, "");
      let u;
      try { u = new URL(url); } catch { continue; }
      if (seen.has(u.href)) continue;
      seen.add(u.href);
      out.push({ href: u.href, origin: u.origin, host: u.hostname.replace(/^www\./, ""), name: m[1] || u.pathname.replace(/\/$/, "") || u.hostname });
    }
    return out;
  });
  let broken = $state<Record<string, boolean>>({});
  const paused = $derived(!!(pn.S && pn.S.agent && pn.S.agent.paused));
  const retry = () => { if (!pn.running) ask(t.q, t.mode); };
</script>

<div class="msg agent">
  <div class="who"><span class="avatar"><Icon name="sparkle" cls="sm" /></span><span>dsurf</span></div>
  {#if !t.old}
    <details class="steps" open={!t.done} hidden={!t.steps.length}>
      <summary><Icon name="list" cls="sm" /><span class="n">{t.steps.length ? `${t.steps.length} ${t.steps.length === 1 ? "step" : "steps"}` : "Steps"}</span></summary>
      {#each t.steps as s, i (i)}
        <div class="step {s.kind}" class:now={s.now}><Icon name={s.kind === "blocked" ? "shield-slash" : s.kind === "note" ? "info" : "cursor-click"} cls="sm" /><span>{s.text}</span></div>
      {/each}
    </details>
  {/if}
  {#snippet answered()}
    <Markdown text={t.answer || ""} cls="answer" />
    {#if sources.length}
      <div class="sources">
        {#each sources as s (s.href)}
          <button class="source" title={s.href} onclick={() => api("open_url", { url: s.href, new_tab: true })}>{#if broken[s.href]}<Icon name="globe-simple" cls="sm" />{:else}<img alt="" src="{s.origin}/favicon.ico" onerror={() => (broken[s.href] = true)} />{/if}<span class="st"><span class="sd">{s.host}</span><span class="sn">{s.name}</span></span></button>
        {/each}
      </div>
    {/if}
    <div class="answer-acts">
      <button class="chip-btn" title="Copy the answer" onclick={() => { navigator.clipboard.writeText(t.answer || "").catch(() => {}); t.copied = true; }}><Icon name="copy" cls="sm" />{t.copied ? "Copied" : "Copy"}</button>
      <button class="chip-btn" title="Ask again" onclick={retry}><Icon name="arrow-clockwise" cls="sm" />Retry</button>
      <button class="chip-btn" title="Carry this to the Work canvas, where helpers can dig deeper" onclick={() => api("continue_in_work", { q: t.q, a: t.answer })}><Icon name="tree-structure" cls="sm" />Continue in Work</button>
    </div>
  {/snippet}
  {#if t.old}
    {@render answered()}
  {:else}
    <div class="answer-box">
      {#if t.answer !== null}{@render answered()}{/if}
      {#if t.error !== null}<div class="error"><Icon name="warning" cls="sm" /><span>{t.error}</span><button class="chip-btn" onclick={retry}><Icon name="arrow-clockwise" cls="sm" />Retry</button></div>{/if}
      {#if t.stopped}<div class="muted stopped">Stopped.</div>{/if}
    </div>
    {#if !t.done}
      <div class="live">
        <span class="dot"></span><span class="t">{t.liveText}</span>
        <!-- Pause = take over: the agent waits before its next step until you hand the tab back. -->
        <button class="chip-btn ghost pause-chip" title={paused ? "Hand the tab back to the agent" : "Take over: the agent waits until you continue"} onclick={() => api(paused ? "agent_resume" : "agent_pause")}><Icon name={paused ? "play" : "pause"} cls="sm" />{paused ? "Continue" : "Pause"}</button>
        <button class="chip-btn ghost" onclick={() => api("agent_stop")}><Icon name="stop" cls="sm" />Stop</button>
      </div>
    {/if}
  {/if}
  {#each t.asks as a (a.id)}<AskCard {a} />{/each}
</div>
