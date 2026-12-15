<script lang="ts">
  import type { Snippet } from "svelte";
  import { words } from "../../lib/actions";
  import { app } from "../state.svelte";

  let { title = "", desc = "", k = "", cls = "", children }: { title?: string; desc?: string | null; k?: string; cls?: string; children?: Snippet } = $props();
  const kw = $derived(`${title} ${desc || ""} ${k}`);
</script>

<div class="row {cls}" use:words={[kw, app.query]}>
  <div class="label">
    <div class="t">{title}</div>
    {#if desc}<div class="d">{desc}</div>{/if}
  </div>
  {#if children}<div class="ctl">{@render children()}</div>{/if}
</div>
