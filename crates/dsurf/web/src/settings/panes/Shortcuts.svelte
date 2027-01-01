<script lang="ts">
  import { app } from "../state.svelte";
  import { api } from "../../lib/bridge";
  import { offered } from "../../lib/ai";
  import { words } from "../../lib/actions";
</script>

<p class="lead">Click a shortcut to change it. Combinations need Ctrl or Alt, or a function key.</p>
<div class="group">
  {#each app.D.shortcuts.filter((s: { command: string }) => offered(app.D, s.command)) as sc (sc.command)}
    {@const rec = app.recording && app.recording.command === sc.command}
    <div class="sc-row" use:words={["shortcut " + sc.label + " " + sc.combo, app.query]}>
      <span class="l">{sc.label}</span>
      {#if sc.custom}
        <span class="custom">custom</span>
        <button class="btn" onclick={() => api("shortcut_reset", { command: sc.command })}>Reset</button>
      {/if}
      <button class="combo kbd-chip" class:none={!sc.combo && !rec && !app.justSet[sc.command]} class:rec title="Click, then press the new keys. Backspace clears; Esc cancels."
        onclick={() => (app.recording = sc)}>{rec ? "Press keys…" : app.justSet[sc.command] || sc.combo || "Not set"}</button>
    </div>
  {/each}
</div>
<div class="toolbar"><button class="btn" onclick={() => api("shortcut_reset", { command: "" })}>Reset all shortcuts</button></div>
