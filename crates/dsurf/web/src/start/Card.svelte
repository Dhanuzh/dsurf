<script lang="ts">
  import type { Snippet } from "svelte";
  import Icon from "../lib/Icon.svelte";

  let { key, icon, title, action = null, children }: {
    key: string; icon: string; title: string; action?: [string, () => void] | null; children: Snippet;
  } = $props();
</script>

<section class="scard w-{key}" aria-label={title}>
  <div class="sh">
    <Icon name={icon} cls="sm" /><span>{title}</span><span class="grow"></span>
    {#if action}<button class="link-btn" onclick={action[1]}>{action[0]}</button>{/if}
  </div>
  {@render children()}
</section>
