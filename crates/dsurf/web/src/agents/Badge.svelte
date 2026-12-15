<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import { STATUS } from "./state.svelte";
  let { st }: { st: string } = $props();
  const s = $derived(STATUS[st] || [st, "info", "muted"]);
</script>

<span class="ag-status {s[2]}"><Icon name={s[1]} cls="sm" />{s[0]}</span>
