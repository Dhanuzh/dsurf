<script lang="ts">
  import IconButton from "../ui/IconButton.svelte";
  import Confirm from "../ui/Confirm.svelte";
  import { app } from "../state.svelte";
  import { api } from "../../lib/bridge";
  import { glyph, icon, words } from "../../lib/actions";

  type Profile = { id: string; name: string; icon: string; color: string };
  const used = (id: string) => app.D.spaces.filter((s: { profile: string }) => s.profile === id).length;
  function save(p: Profile, patch: Partial<Profile>) {
    api("profile_update", { id: p.id, name: p.name, icon: p.icon, color: p.color, ...patch });
  }
  let newIcon = $state("ph:briefcase");
  let newName = $state("");
  let newColor = $state("#4aa3df");
</script>

<p class="lead">A profile is a separate set of logins, cookies and site data. Give a space a profile and everything in it stays signed in to that account — e.g. a Work space and a Personal space with different Google accounts.</p>
<h2>Profiles</h2>
<div class="group">
  <div class="item-row" use:words={["default profile", app.query]}>
    <div class="swatch" style:background="var(--muted)" use:icon={["user-circle", "sm"]}></div>
    <span class="grow">Default</span>
    <span class="chip">{app.D.spaces.filter((s: { profile: string }) => !s.profile).length} spaces</span>
  </div>
  {#each app.D.prefs.profiles as p (p.id)}
    <div class="item-row" use:words={["profile " + p.name, app.query]}>
      <div class="swatch" style:background={p.color} use:glyph={[p.icon, "sm"]}></div>
      <IconButton value={p.icon} onpick={(v) => save(p, { icon: v })} />
      <input class="input name" aria-label="Profile name" value={p.name} onchange={(e) => save(p, { name: e.currentTarget.value })} />
      <input type="color" aria-label={"Colour of " + p.name} value={p.color} onchange={(e) => save(p, { color: e.currentTarget.value })} />
      <span class="chip">{used(p.id)} spaces</span>
      <Confirm label="Delete" ask="Deletes its logins. Sure?" disabled={used(p.id) > 0}
        title={used(p.id) ? "Move its spaces to another profile first" : ""} onconfirm={() => api("profile_delete", { id: p.id })} />
    </div>
  {/each}
  <div class="item-row">
    <IconButton value={newIcon} onpick={(v) => (newIcon = v)} />
    <input class="input name" aria-label="New profile name" placeholder="Profile name, e.g. Work" bind:value={newName} />
    <input type="color" aria-label="New profile colour" bind:value={newColor} />
    <button class="btn primary" onclick={() => {
      if (!newName.trim()) return;
      api("profile_new", { name: newName.trim(), icon: newIcon, color: newColor });
      newName = "";
    }}>Create profile</button>
  </div>
</div>
