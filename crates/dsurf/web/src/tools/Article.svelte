<script lang="ts">
  // A saved article: plain text blocks, so nothing of the site runs here.
  import Icon from "../lib/Icon.svelte";
  import { api } from "../lib/bridge";
  import { page } from "./state.svelte";

  const a = $derived(page.article);
  const TAGS: Record<string, string> = { h1: "h2", h2: "h2", h3: "h3", h4: "h4", h5: "h4", h6: "h4", blockquote: "blockquote", pre: "pre", li: "li", figcaption: "small" };
</script>

<main class="reading">
  {#if a}
    <div class="site">{a.site}</div>
    <h1>{a.title}</h1>
    <div class="by">{[a.byline, a.at ? `Saved ${new Date(a.at * 1000).toLocaleDateString(undefined, { day: "numeric", month: "long", year: "numeric" })}` : ""].filter(Boolean).join(" · ")}
      <button class="btn small" onclick={() => api("open_url", { url: a.url, new_tab: true })}><Icon name="arrow-square-out" cls="sm" />Open the site</button></div>
    {#each a.blocks as b, i (i)}
      <svelte:element this={TAGS[b.t] || "p"} class={b.t}>{b.x}</svelte:element>
    {/each}
    <p class="end">Text only: pictures and videos are not kept.</p>
  {/if}
</main>

<style>
  .reading { max-width: 700px; margin: 0 auto; padding: 48px 24px 96px; font-size: 17px; line-height: 1.7; user-select: text; overflow-wrap: anywhere; }
  .site { color: var(--muted); font-size: var(--t-label); }
  h1 { font-size: 32px; line-height: 1.2; letter-spacing: -.02em; margin: 6px 0 10px; }
  .by { display: flex; flex-wrap: wrap; align-items: center; gap: 12px; color: var(--muted); font-size: var(--t-label); margin-bottom: 28px; }
  p { margin: 0 0 1em; }
  li { margin: 0 0 .4em 1.2em; }
  pre { overflow-x: auto; padding: 12px; border-radius: var(--radius-ctl); background: var(--hover); font: 14px/1.5 ui-monospace, Consolas, monospace; white-space: pre-wrap; }
  blockquote { margin: 0 0 1em; padding-left: 1em; border-left: 3px solid var(--border-strong); color: var(--text-2); }
  .end { margin-top: 40px; color: var(--muted); font-size: var(--t-label); }
</style>
