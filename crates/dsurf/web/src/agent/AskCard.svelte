<script lang="ts">
  // An approval ("The agent wants to…") or a question with choices
  // (dcode-ai's ask_question). Once answered it becomes a step line.
  import { onMount } from "svelte";
  import { api } from "../lib/bridge";
  import type { Ask } from "./state.svelte";

  let { a }: { a: Ask } = $props();
  let deny: HTMLButtonElement | undefined = $state();
  let picked = $state<string[]>([]);
  let own = $state("");
  onMount(() => { if (a.type === "approval" && !a.answered) deny?.focus(); });
  function approve(ok: boolean, always = false) {
    api("agent_approve", { allow: ok, always });
    a.answered = always ? "Always allowed" : ok ? "Allowed" : "Denied";
  }
  function done(label: string, args: Record<string, unknown>) {
    api("agent_answer", args);
    a.answered = `Answered: ${label}`;
  }
  const q = $derived(a.q || {});
</script>

{#if a.answered}
  <div class="step">{a.answered}</div>
{:else if a.type === "approval"}
  <div class="approval">
    <div class="q">The agent wants to:</div><div>{a.why}</div>
    <div class="btns">
      <button class="allow" onclick={() => approve(true)}>Allow</button>
      {#if a.canAlways}<button class="allow" title="Don't ask again for this kind of action" onclick={() => approve(true, true)}>Always allow</button>{/if}
      <button bind:this={deny} onclick={() => approve(false)}>Deny</button>
    </div>
  </div>
{:else}
  <div class="approval question">
    {#if q.header}<div class="qh">{q.header}</div>{/if}
    <div class="q">{q.prompt || "The agent asks:"}</div>
    <div class="qopts">
      {#each q.options || [] as o (o.id)}
        <button class="qopt" class:on={picked.includes(o.id)} onclick={() => {
          if (!q.multi_select) { done(o.label, { optionIds: [o.id] }); return; }
          picked = picked.includes(o.id) ? picked.filter((x) => x !== o.id) : [...picked, o.id];
        }}><b>{o.label}</b>{#if o.description}<span>{o.description}</span>{/if}</button>
      {/each}
    </div>
    {#if q.allow_custom !== false}
      <input class="qown" placeholder="Or write your own answer…" bind:value={own} onkeydown={(e) => { if (e.key === "Enter" && own.trim()) done(own.trim(), { text: own.trim() }); }} />
    {/if}
    <div class="btns">
      {#if q.multi_select}<button class="allow" disabled={!picked.length} onclick={() => done((q.options || []).filter((o: { id: string }) => picked.includes(o.id)).map((o: { label: string }) => o.label).join(", "), { optionIds: [...picked] })}>Send</button>{/if}
      {#if q.allow_custom !== false}<button onclick={() => { if (own.trim()) done(own.trim(), { text: own.trim() }); }}>Answer</button>{/if}
      {#if q.suggested_answer}<button title={q.suggested_answer} onclick={() => done(q.suggested_answer, { suggested: true })}>Use suggestion: {q.suggested_answer.length > 40 ? q.suggested_answer.slice(0, 39) + "…" : q.suggested_answer}</button>{/if}
    </div>
  </div>
{/if}
