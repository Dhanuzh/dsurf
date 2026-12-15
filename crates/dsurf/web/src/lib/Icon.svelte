<script lang="ts">
  // One of dsurf's icons (icons.js) as a bare <svg class="ic …">, the same
  // element the plain pages insert, so their CSS applies unchanged.
  let { name, cls = "" }: { name: string; cls?: string } = $props();
  const svg = $derived(dsurfIcons.ic(name, cls).outerHTML);
</script>

{@html svg}
