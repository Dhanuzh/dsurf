<script lang="ts">
  import Row from "./Row.svelte";
  import { app } from "../state.svelte";
  import { setPref } from "../../lib/bridge";

  let { key, title, desc = "" }: { key: string; title: string; desc?: string } = $props();
</script>

<Row {title} {desc}>
  <input class="switch" type="checkbox" aria-label={title} checked={!!app.D.prefs[key]} onchange={(e) => setPref({ [key]: e.currentTarget.checked })} />
</Row>
