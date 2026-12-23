<script lang="ts">
  import type { Snippet } from "svelte";
  import { words } from "../../lib/actions";
  import { app } from "../state.svelte";

  let { title = "", desc = "", k = "", cls = "", children }: { title?: string; desc?: string | null; k?: string; cls?: string; children?: Snippet } = $props();
  // A control without a name of its own goes by the row's title.
  let ctl = $state<HTMLElement>();
  $effect(() => {
    for (const c of ctl?.querySelectorAll<HTMLInputElement>("input, select, textarea") ?? []) {
      if (!c.labels?.length && !c.hasAttribute("aria-label") && !c.title) c.setAttribute("aria-label", title);
    }
  });
  const kw = $derived(`${title} ${desc || ""} ${k}`);
</script>

<div class="row {cls}" use:words={[kw, app.query]}>
  <div class="label">
    <div class="t">{title}</div>
    {#if desc}<div class="d">{desc}</div>{/if}
  </div>
  {#if children}<div class="ctl" bind:this={ctl}>{@render children()}</div>{/if}
</div>
