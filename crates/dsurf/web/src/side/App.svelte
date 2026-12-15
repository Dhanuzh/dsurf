<script lang="ts">
  // The sidebar is drawn once the browser has sent its first state.
  import Side from "./Side.svelte";
  import { sd } from "./state.svelte";
</script>

{#if sd.S}<Side />{/if}
