<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import Fav from "../lib/Fav.svelte";
  import Empty from "./Empty.svelte";
  import { api } from "../lib/bridge";
  import { host, lib } from "./state.svelte";
</script>

<div class="lib-head"><h1>Recently closed</h1><button class="btn primary" onclick={() => api("closed_reopen")}><Icon name="arrow-counter-clockwise" cls="sm" />Reopen last</button></div>
{#if !lib.L.closed.length}
  <Empty icon="arrow-counter-clockwise" title="No closed tabs" text="Tabs you close in this session can be reopened from here, or with Ctrl+Shift+T." />
{:else}
  <div class="list">
    {#each lib.L.closed as c, i (i)}
      <div class="entry" role="link" tabindex="-1" onclick={() => api("open_url", { url: c.url, new_tab: true })} onkeydown={() => {}}><Fav url={c.url} /><div class="txt"><div class="t">{c.title || host(c.url)}</div><div class="u">{c.url}</div></div></div>
    {/each}
  </div>
{/if}
