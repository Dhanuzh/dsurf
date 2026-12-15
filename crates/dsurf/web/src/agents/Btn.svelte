<script lang="ts">
  // A button that does not pass its click to the card under it.
  import Icon from "../lib/Icon.svelte";
  let { label = "", icon = "", title = "", cls = "btn small", disabled = false, onclick }: { label?: string; icon?: string; title?: string; cls?: string; disabled?: boolean; onclick: (e: MouseEvent) => void } = $props();
</script>

<button class={cls} {disabled} title={title || undefined} aria-label={title || undefined} onclick={(e) => { e.stopPropagation(); onclick(e); }}>{#if icon}<Icon name={icon} cls="sm" />{/if}{label}</button>
