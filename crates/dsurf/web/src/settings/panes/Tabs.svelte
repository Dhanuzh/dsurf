<script lang="ts">
  import Toggle from "../ui/Toggle.svelte";
  import Select from "../ui/Select.svelte";
  import Row from "../ui/Row.svelte";
  import { app } from "../state.svelte";
  import { setPref } from "../../lib/bridge";

  const awake = $derived((app.D.prefs.awake_sites || []) as string[]);
  let site = $state("");
  function add(e: Event) {
    e.preventDefault();
    const s = site.trim();
    if (!s) return;
    setPref({ awake_sites: [...awake, s] });
    site = "";
  }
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
  <Toggle key="pinned_links_out" title="Links to other sites open in a new tab" desc="A pinned tab stays on its own site. Sign-in links still open in place. Hold Ctrl for a background tab." />
  <Toggle key="restore_pinned_on_start" title="Restore pinned tabs to their pinned URL on startup" />
</div>
<h2>Switching and memory</h2>
<div class="group">
  <Toggle key="ctrl_tab_mru" title="Ctrl+Tab cycles by recent use" desc="Off follows the sidebar order." />
  <Toggle key="tab_sleep" title="Put background tabs to sleep" desc="Off: every tab keeps running at full speed (meetings, chats and music never stop). Tabs from last time load in the background after dsurf starts. On: tabs you leave alone are paused, then unloaded, sooner when the PC is low on memory; tabs from last time load when you open them. Restart dsurf after changing this." />
  {#if app.D.prefs.tab_sleep}
    <Select key="sleep_after_minutes" title="Pause background tabs after" desc="Paused tabs free most of their memory and come back instantly. After longer they unload and reload when you open them. Your most recent background tabs, calls, playing media, picture-in-picture, sites that send you notifications and unsaved forms stay awake." options={[
      [5, "5 minutes"], [10, "10 minutes"], [15, "15 minutes"], [30, "30 minutes"], [60, "1 hour"], [120, "2 hours"],
    ]} />
    <Select key="memory_mode" title="Background tab memory" desc="Save memory: one recent tab stays ready; paused tabs unload after twice the pause time. Balanced: two stay ready; unload after three times. Keep ready: five stay ready; unload after eight times. Low memory on the PC always comes first." options={[
      ["save", "Save memory"], ["balanced", "Balanced"], ["ready", "Keep ready"],
    ]} />
    <Row title="Always keep awake" desc="Tabs on these sites are never paused or unloaded (and their subdomains)." k="keep awake sleep exceptions sites">
      <form class="awake-add" onsubmit={add}>
        <input class="input" style="width: 200px" aria-label="Site to keep awake" placeholder="mail.google.com" bind:value={site} />
        <button class="btn" type="submit">Add</button>
      </form>
    </Row>
    {#each awake as s (s)}
      <Row title={s} desc="Kept awake" k="keep awake site">
        <button class="btn" onclick={() => setPref({ awake_sites: awake.filter((x) => x !== s) })}>Remove</button>
      </Row>
    {/each}
  {/if}
  <Toggle key="naps" title="Naps: pause background tabs beyond the five most recent" desc="Older background tabs stop running scripts after a minute (they keep their place and wake instantly). Saves CPU and battery; chat and mail tabs may miss notifications until you open them." />
  <Select key="archive_after_hours" title="Close tabs you have not looked at for" desc="Like Arc's auto-archive: pinned tabs, Essentials and folders stay. Closed tabs can be reopened from Library › Recently closed." options={[
    [0, "Never"], [12, "12 hours"], [24, "1 day"], [72, "3 days"], [168, "1 week"], [720, "30 days"],
  ]} />
  <Toggle key="auto_pip" title="Picture-in-picture when you leave a playing video" desc="The video keeps playing in a small window and returns when you go back to its tab." />
</div>

<style>
  .awake-add { display: flex; gap: var(--space-2, 8px); align-items: center; }
</style>
