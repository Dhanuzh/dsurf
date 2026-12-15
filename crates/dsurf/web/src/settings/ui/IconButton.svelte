<script lang="ts">
  import { glyph } from "../../lib/actions";
  import { app } from "../state.svelte";

  let { value, onpick }: { value: string; onpick: (v: string) => void } = $props();
</script>

<button class="icon-pick" title="Change icon" use:glyph={[value]}
  onclick={() => (app.modal = { kind: "icon", current: value, pick: onpick })}></button>
