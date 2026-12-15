<script lang="ts">
  import { host } from "../lib/util";
  import { st } from "./state.svelte";

  // The site's own icon (as dsurf last saw it on its pages), else its
  // /favicon.ico, else its first letter on a colour made from its name.
  let { url, cls = "tfav" }: { url: string; cls?: string } = $props();
  const h = $derived(host(url));
  const sources = $derived.by(() => {
    const out: string[] = [];
    const seen = st.D && st.D.icons ? st.D.icons[h] : "";
    if (seen) out.push(seen);
    try { out.push(new URL(url).origin + "/favicon.ico"); } catch { /* not a URL */ }
    return out;
  });
  let tried = $state(0);
  $effect(() => { void sources; tried = 0; });
  const hue = $derived.by(() => { let n = 0; for (const c of h) n = (n * 31 + c.charCodeAt(0)) >>> 0; return n % 360; });
</script>

{#if tried >= sources.length}
  <span class={cls} style:background={`hsl(${hue} 45% 44%)`} style:color="#fff">{(h[0] || "•").toUpperCase()}</span>
{:else}
  <span class={cls}><img alt="" src={sources[tried]} onerror={() => tried++} /></span>
{/if}
