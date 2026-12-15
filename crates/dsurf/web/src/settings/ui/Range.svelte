<script lang="ts">
  import Row from "./Row.svelte";
  import { app } from "../state.svelte";
  import { setPref } from "../../lib/bridge";

  let { key, title, desc = "", min, max, step, unit }: { key: string; title: string; desc?: string; min: number; max: number; step: number; unit: string } = $props();
  // What the slider shows while dragging (saved on release).
  let live = $state<number | null>(null);
  const shown = $derived(live ?? Number(app.D.prefs[key]));
  const fill = $derived(((shown - min) / (max - min)) * 100 + "%");
</script>

<Row {title} {desc}>
  <input class="range" type="range" {min} {max} {step} value={app.D.prefs[key]} aria-label={title} style:--fill={fill}
    oninput={(e) => (live = Number(e.currentTarget.value))}
    onchange={(e) => { setPref({ [key]: Number(e.currentTarget.value) }); live = null; }} />
  <span class="val">{shown}{unit}</span>
</Row>
