<script lang="ts">
  // A tab's or site's icon: its own favicon (https), else /favicon.ico,
  // else the first letter of the host; "•" for other pages.
  let { t }: { t: { url: string; favicon?: string } } = $props();
  const u = $derived.by(() => { try { const x = new URL(t.url); return x.protocol === "https:" ? x : null; } catch { return null; } });
  const src = $derived(u ? (t.favicon && /^https:/.test(t.favicon) ? t.favicon : `${u.origin}/favicon.ico`) : "");
  let failed = $state("");
</script>

{#if src && failed !== src}<span class="icon"><img {src} alt="" onerror={() => (failed = src)} /></span>
{:else}<span class="icon letter">{u ? u.hostname.replace(/^www\./, "")[0].toUpperCase() : "•"}</span>{/if}
