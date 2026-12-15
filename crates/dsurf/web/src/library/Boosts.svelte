<script lang="ts">
  import Empty from "./Empty.svelte";
  import { api } from "../lib/bridge";
  import { lib } from "./state.svelte";
</script>

<div class="lib-head"><h1>Boosts</h1></div>
<p class="muted">Boosts restyle a website just for you: colours, dark mode, fonts, text size and your own CSS. Open a site and press Ctrl+Alt+B.</p>
{#if !lib.L.boosts.length}
  <Empty icon="magic-wand" title="No boosts yet" text="A boost restyles a site the way you like: colours, fonts, hidden clutter. Open a site and press Ctrl+Alt+B." />
{:else}
  <div class="boost-cards">
    {#each lib.L.boosts as b (b.host)}
      <div class="bcard">
        <div class="sw" style:background={b.color ? `linear-gradient(135deg, hsl(${b.hue} 80% 55%), hsl(${(b.hue + 40) % 360} 80% 45%))` : b.invert ? "linear-gradient(135deg,#111,#444)" : "var(--hover)"}></div>
        <div class="h">{b.host}</div>
        <div class="muted">{[b.color && "colour", b.invert && "dark mode", b.font && "font", !b.enabled && "off"].filter(Boolean).join(" · ") || "custom"}</div>
        <div class="opt"><button class="btn" onclick={() => api("open_url", { url: "https://" + b.host + "/", new_tab: true })}>Open</button><span class="grow"></span><button class="btn danger" onclick={() => api("boost_delete", { host: b.host })}>Delete</button></div>
      </div>
    {/each}
  </div>
{/if}
