<script lang="ts">
  import Toggle from "../ui/Toggle.svelte";
  import Select from "../ui/Select.svelte";
</script>

<p class="lead">Glance previews a link in a floating card without leaving the page. Open it as a tab, split with it, or press Esc.</p>
<div class="group">
  <Toggle key="glance" title="Enable Glance" />
  <Select key="glance_trigger" title="Open Glance with" desc="Hold this key and click a link." options={[
    ["alt", "Alt + click"], ["ctrl", "Ctrl + click"], ["shift", "Shift + click"], ["meta", "Windows / Cmd + click"],
  ]} />
</div>
