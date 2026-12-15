<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  let { icon, title, text = "", action }: { icon: string; title: string; text?: string; action?: [string, () => void, string] } = $props();
</script>

<div class="empty big-empty">
  <span class="e-ic"><Icon name={icon} /></span>
  <div class="e-t">{title}</div>
  {#if text}<div class="e-d">{text}</div>{/if}
  {#if action}<button class="btn primary" onclick={action[1]}><Icon name={action[2]} cls="sm" />{action[0]}</button>{/if}
</div>
