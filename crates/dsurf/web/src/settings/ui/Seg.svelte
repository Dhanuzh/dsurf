<script lang="ts">
  import Row from "./Row.svelte";
  import { app } from "../state.svelte";
  import { setPref } from "../../lib/bridge";

  type V = string | number | boolean;
  let { key, title, desc = "", options, value = undefined }: {
    key: string | ((v: V) => void); title: string; desc?: string; options: [V, string][]; value?: V;
  } = $props();
  const cur = $derived(value !== undefined ? value : typeof key === "string" ? app.D.prefs[key] : undefined);
  function pick(v: V) {
    if (typeof key === "function") key(v);
    else setPref({ [key]: v });
  }
</script>

<Row {title} {desc}>
  <div class="seg" role="group" aria-label={title}>
    {#each options as [v, label] (String(v))}
      <button aria-pressed={v === cur} onclick={() => pick(v)}>{label}</button>
    {/each}
  </div>
</Row>
