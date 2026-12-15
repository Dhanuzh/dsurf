<script lang="ts">
  // Markdown drawn by md.js into a div.md (plus cls); links open through onLink.
  import { api } from "./bridge";

  let { text, cls = "", onLink = (url: string) => api("open_url", { url, new_tab: true }) }: { text: string; cls?: string; onLink?: (url: string) => void } = $props();
</script>

<div class="md {cls}" {@attach (node) => { node.replaceChildren(...dsurfMarkdown(text, onLink).childNodes); }}></div>
