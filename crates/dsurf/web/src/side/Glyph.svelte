<script lang="ts">
  // A space, folder or profile icon: a symbol ("ph:name") or an emoji/letter.
  let { v, cls = "" }: { v: string; cls?: string } = $props();
  const html = $derived(dsurfIcons.glyph(v, cls).outerHTML);
</script>

{@html html}
