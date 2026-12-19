<script lang="ts" module>
  // Icons that failed once are not tried again (until the sidebar reloads).
  const broken = new Set<string>();
</script>

<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import { PAGE_TABS, sd, type Json } from "./state.svelte";

  let { tab }: { tab: Json } = $props();
  const page = $derived(tab.page && PAGE_TABS[tab.page]);
  const src = $derived.by(() => {
    if (tab.favicon && /^https:/.test(tab.favicon)) return tab.favicon;
    // Page did not report one (yet): try the site's default icon.
    try { const u = new URL(tab.url); if (u.protocol === "https:") return `${u.origin}/favicon.ico`; } catch { /* not a URL */ }
    return "";
  });
  let failed = $state("");
  const ok = $derived(!!src && failed !== src && !broken.has(src));
  // No favicon: a tile in a colour picked from the site's name.
  const host = $derived.by(() => { try { return new URL(tab.url).hostname.replace(/^www\./, ""); } catch { return ""; } });
  // The browser's copy of the icon: drawn at once, no download.
  const kept = $derived(sd.icons[host] || "");
  const letter = $derived.by(() => { try { return new URL(tab.url).hostname.replace(/^www\./, "")[0].toUpperCase(); } catch { return "•"; } });
  const hue = $derived.by(() => { let h = 0; for (const c of host) h = (h * 31 + c.charCodeAt(0)) >>> 0; return String(h % 360); });
</script>

{#if page}<span class="fav img page"><Icon name={page[0]} /></span>
{:else if kept}<span class="fav img"><img decoding="sync" src={kept} alt="" /></span>
{:else if ok}<span class="fav img"><img decoding="async" {src} alt="" onerror={() => { broken.add(src); failed = src; }} /></span>
{:else if !tab.url || tab.url === "about:blank"}<span class="fav img"><Icon name="globe-simple" cls="sm" /></span>
{:else}<span class="fav letter" style:--lt-h={hue}>{letter}</span>{/if}
