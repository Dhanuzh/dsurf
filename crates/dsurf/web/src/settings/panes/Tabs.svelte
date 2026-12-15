<script lang="ts">
  import Toggle from "../ui/Toggle.svelte";
  import Select from "../ui/Select.svelte";
</script>

<h2>Closing tabs</h2>
<div class="group">
  <Toggle key="recent_on_close" title="Switch to the most recently used tab when closing" desc="Off selects the neighbouring tab." />
  <Toggle key="close_on_back" title="Back on a link-opened tab returns to its opener" desc="When the tab has no history, Back closes it and selects the tab that opened it." />
</div>
<h2>Pinned tabs and Essentials</h2>
<div class="group">
  <Select key="pinned_close" title="Closing a pinned tab" desc="What Ctrl+W does on a pinned or Essential tab." options={[
    ["reset_unload_switch", "Reset URL, unload and switch to next tab"],
    ["unload_switch", "Unload and switch to next tab"],
    ["reset_switch", "Reset URL and switch to next tab"],
    ["switch", "Switch to next tab"],
    ["reset", "Reset URL"],
    ["close", "Close tab"],
  ]} />
  <Toggle key="restore_pinned_on_start" title="Restore pinned tabs to their pinned URL on startup" />
</div>
<h2>Switching and memory</h2>
<div class="group">
  <Toggle key="ctrl_tab_mru" title="Ctrl+Tab cycles by recent use" desc="Off follows the sidebar order." />
  <Select key="sleep_after_minutes" title="Put background tabs to sleep after" desc="Sleeping tabs free their memory and reload when you open them. Playing media and unsaved forms are kept awake." options={[
    [0, "Never (only under memory pressure)"], [5, "5 minutes"], [10, "10 minutes"], [15, "15 minutes"], [30, "30 minutes"], [60, "1 hour"], [120, "2 hours"],
  ]} />
  <Toggle key="naps" title="Naps: pause background tabs beyond the five most recent" desc="Older background tabs stop running scripts after a minute (they keep their place and wake instantly). Saves CPU and battery; chat and mail tabs may miss notifications until you open them." />
  <Select key="archive_after_hours" title="Close tabs you have not looked at for" desc="Like Arc's auto-archive: pinned tabs, Essentials and folders stay. Closed tabs can be reopened from Library › Recently closed." options={[
    [0, "Never"], [12, "12 hours"], [24, "1 day"], [72, "3 days"], [168, "1 week"], [720, "30 days"],
  ]} />
  <Toggle key="auto_pip" title="Picture-in-picture when you leave a playing video" desc="The video keeps playing in a small window and returns when you go back to its tab." />
</div>
