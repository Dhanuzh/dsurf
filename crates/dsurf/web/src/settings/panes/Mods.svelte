<script lang="ts">
  import { app } from "../state.svelte";
  import { api } from "../../lib/bridge";
  import { words } from "../../lib/actions";

  type Mod = { id: string; name: string; description: string; css: string; enabled: boolean; builtin: boolean };
  const mine = $derived(app.D.prefs.mods.filter((m: Mod) => !m.builtin));
  const gallery = $derived(app.D.prefs.mods.filter((m: Mod) => m.builtin));
</script>

{#snippet card(m: Mod)}
  <div class="mod" use:words={["mod " + m.name + " " + m.description, app.query]}>
    <div class="top">
      <span class="n">{m.name}</span>
      <input class="switch" type="checkbox" aria-label={(m.enabled ? "Turn off " : "Turn on ") + m.name} checked={m.enabled} onchange={(e) => api("mod_toggle", { id: m.id, enabled: e.currentTarget.checked })} />
    </div>
    <div class="desc">{m.description || "Your CSS"}</div>
    <div class="acts">
      {#if !m.builtin}
        <button class="btn" onclick={() => (app.modal = { kind: "mod", mod: m, readOnly: false })}>Edit</button>
        <button class="btn danger" onclick={() => api("mod_remove", { id: m.id })}>Remove</button>
      {:else}
        <button class="btn" onclick={() => (app.modal = { kind: "mod", mod: m, readOnly: true })}>View CSS</button>
      {/if}
    </div>
  </div>
{/snippet}

<p class="lead">Mods restyle dsurf itself. Zen's own mods target Firefox and do not apply here; dsurf mods use the same idea for dsurf's interface.</p>
<div class="toolbar">
  <button class="btn primary" onclick={() => (app.modal = { kind: "mod", mod: null, readOnly: false })}>New mod</button>
  <button class="btn" onclick={() => (app.modal = { kind: "import-mods" })}>Import</button>
  <button class="btn" onclick={() => api("mods_export")}>Export</button>
  <button class="btn" onclick={() => api("mod_toggle", { id: "*", enabled: true })}>Enable all</button>
  <button class="btn" onclick={() => api("mod_toggle", { id: "*", enabled: false })}>Disable all</button>
</div>
<h2>Gallery</h2>
<div class="mods">{#each gallery as m (m.id)}{@render card(m)}{/each}</div>
<h2>Your mods</h2>
<div class="mods">
  {#each mine as m (m.id)}{@render card(m)}{:else}
    <div class="muted">No mods of your own yet. Mods are CSS for dsurf's interface (sidebar, address bar, panels); the elements have readable ids like #tabs, .tab, #essentials.</div>
  {/each}
</div>
