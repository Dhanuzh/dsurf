<script lang="ts">
  // A local site before and after the agent's run, under one slider.
  import { page } from "./state.svelte";
  const p = $derived(page.proof);
  let at = $state(50);
</script>

<main class="dayview proof">
  <h1>Before and after</h1>
  {#if p?.before && p?.after}
    <p class="dv-lead">{p.url}</p>
    <div class="pf-box">
      <img src="data:image/jpeg;base64,{p.after}" alt="The page after the run" />
      <img src="data:image/jpeg;base64,{p.before}" alt="The page before the run" style:clip-path="inset(0 {100 - at}% 0 0)" />
      <span class="pf-line" style:left="{at}%"></span><span class="pf-tag">Before</span><span class="pf-tag right">After</span>
    </div>
    <input type="range" min="0" max="100" bind:value={at} aria-label="How much of the page before shows" />
  {:else}<div class="dv-none">Run the agent on a local site, then come back.</div>{/if}
</main>
<style>
  .proof { max-width: 1200px; }
  .pf-box { position: relative; overflow: hidden; border-radius: var(--radius); border: 1px solid var(--border); }
  .pf-box img { display: block; width: 100%; }
  .pf-box img + img { position: absolute; inset: 0; }
  .pf-line { position: absolute; top: 0; bottom: 0; width: 2px; background: var(--accent); }
  .pf-tag { position: absolute; top: 8px; left: 8px; padding: 2px 8px; border-radius: 8px; background: var(--pop); font-size: 12px; }
  .pf-tag.right { left: auto; right: 8px; }
  input { width: 100%; margin-top: 12px; }
</style>
