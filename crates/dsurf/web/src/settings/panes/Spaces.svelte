<script lang="ts">
  import IconButton from "../ui/IconButton.svelte";
  import Confirm from "../ui/Confirm.svelte";
  import { app } from "../state.svelte";
  import { api, apiRefresh } from "../../lib/bridge";
  import { glyph, words } from "../../lib/actions";

  const profiles = $derived([["", "Default profile"], ...app.D.prefs.profiles.map((p: { id: string; name: string }) => [p.id, p.name])]);
  let newName = $state("");
  function add() {
    if (newName.trim()) { apiRefresh("new_workspace", { text: newName.trim() }); newName = ""; }
  }
</script>

<h2>Your spaces</h2>
<div class="group">
  {#each app.D.spaces as sp (sp.id)}
    <div class="item-row" use:words={["space " + sp.name, app.query]}>
      <div class="swatch" style:background={sp.color} use:glyph={[sp.icon, "sm"]}></div>
      <IconButton value={sp.icon} onpick={(v) => apiRefresh("set_workspace_icon", { workspace: sp.id, text: v })} />
      <input aria-label="Space name" class="input name" value={sp.name} onchange={(e) => { const v = e.currentTarget.value.trim(); if (v) apiRefresh("rename_workspace", { workspace: sp.id, text: v }); }} />
      <span class="chip">{sp.tabs} tabs</span>
      <select class="input" title="Profile: logins and cookies of this space" onchange={(e) => api("set_workspace_profile", { workspace: sp.id, profile: e.currentTarget.value })}>
        {#each profiles as [id, label] (id)}<option value={id} selected={id === sp.profile}>{label}</option>{/each}
      </select>
      <button class="btn" onclick={() => { api("switch_workspace", { workspace: sp.id }); api("theme_picker"); }}>Theme…</button>
      <Confirm label="Delete" ask="Closes its tabs. Delete?" disabled={app.D.spaces.length < 2} onconfirm={() => apiRefresh("delete_workspace", { workspace: sp.id })} />
    </div>
  {/each}
  <div class="item-row">
    <input aria-label="New space name" class="input name" placeholder="New space name" bind:value={newName} onkeydown={(e) => e.key === "Enter" && add()} />
    <button class="btn primary" onclick={add}>Add space</button>
  </div>
</div>
<h2>Site routing</h2>
<div class="group">
  {#if !app.D.routes.length}<div class="empty">No site rules. Use the command palette: “Always open this site in this workspace”.</div>{/if}
  {#each app.D.routes as r (r.site)}
    <div class="item-row" use:words={["route " + r.site + " " + r.space, app.query]}>
      <span class="grow">{r.site}</span><span class="chip">{r.space}</span>
      <button class="btn" onclick={() => api("route_remove", { site: r.site })}>Remove</button>
    </div>
  {/each}
</div>
