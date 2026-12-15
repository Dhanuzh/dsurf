<script lang="ts">
  import Row from "./Row.svelte";
  import { app } from "../state.svelte";
  import { setPref } from "../../lib/bridge";

  type V = string | number;
  let { key, title, desc = "", options }: { key: string; title: string; desc?: string; options: [V, string][] } = $props();
  function change(e: Event & { currentTarget: HTMLSelectElement }) {
    const s = e.currentTarget.value;
    const opt = options.find(([v]) => String(v) === s);
    setPref({ [key]: opt ? opt[0] : s });
  }
</script>

<Row {title} {desc}>
  <select class="input" aria-label={title} onchange={change}>
    {#each options as [v, label] (String(v))}
      <option value={String(v)} selected={v === app.D.prefs[key]}>{label}</option>
    {/each}
  </select>
</Row>
