<script lang="ts">
  import Row from "./Row.svelte";
  import { app } from "../state.svelte";
  import { setPref } from "../../lib/bridge";

  let { key, title, desc = "", placeholder = "" }: { key: string; title: string; desc?: string; placeholder?: string } = $props();
</script>

<Row {title} {desc}>
  <input class="input" style="width: 280px" aria-label={title} {placeholder} value={app.D.prefs[key] || ""}
    onchange={(e) => setPref({ [key]: e.currentTarget.value.trim() })} />
</Row>
