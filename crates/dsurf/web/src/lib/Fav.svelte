<script lang="ts">
  // A site's icon in a span.fav: its /favicon.ico (https only), else the
  // first letter of the host when the icon fails, else a dot.
  import { host } from "./util";

  let { url }: { url: string } = $props();
  const src = $derived.by(() => { try { const u = new URL(url); return u.protocol === "https:" ? u.origin + "/favicon.ico" : ""; } catch { return ""; } });
  let failed = $state("");
</script>

<span class="fav">{#if src && failed !== src}<img {src} alt="" onerror={() => (failed = src)} />{:else if src}{host(url)[0]?.toUpperCase() || "•"}{:else}•{/if}</span>
