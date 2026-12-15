<script lang="ts">
  import Row from "../ui/Row.svelte";
  import Toggle from "../ui/Toggle.svelte";
  import Confirm from "../ui/Confirm.svelte";
  import { app } from "../state.svelte";
  import { api } from "../../lib/bridge";

  const a = $derived(app.D.about);
  const u = $derived(app.update);
  function check() { app.update = { state: "checking" }; api("check_update"); }
</script>

<div class="group">
  <div class="about-hero">
    <img class="big-logo" src="logo.png" alt="" />
    <div><h1>dsurf</h1><div class="muted">Version {a.version} · {a.engine}</div></div>
  </div>
  <div class="kv">
    {#each [["Engine", a.engine], ["Platform", a.os], ["Profile folder", a.profile_dir || "—"], ["Downloads", a.downloads_default]] as [k, v] (k)}
      <div class="k">{k}</div><div class="v">{v}</div>
    {/each}
  </div>
</div>
<div class="group">
  <Row title="Default browser" desc={a.is_default ? "dsurf opens your links." : "Links from other apps open in another browser."}>
    {#if a.is_default}<span class="chip ok-chip">dsurf is the default</span>
    {:else}<button class="btn primary" onclick={() => api("make_default_browser")}>Make dsurf the default</button>{/if}
  </Row>
  <Row title="Updates" desc={`You have version ${a.version}.`}>
    <span class="muted" id="update-state">
      {#if a.update_ready && !u}
        Version {a.update_ready} is downloaded. <button class="btn primary" onclick={() => api("update_apply")}>Restart to update</button>
      {:else if u && u.state === "checking"}Checking…
      {:else if u && u.state === "available"}
        Version {u.version} is out.
        {#if u.installable}
          <button class="btn primary" onclick={() => { app.update = { state: "downloading" }; api("update_install"); }}>Update and restart</button>
          <button class="btn" onclick={() => api("open_update", { url: u.page })}>What's new</button>
        {:else}
          <button class="btn primary" onclick={() => api("open_update", { url: u.asset || u.page })}>Get it</button>
        {/if}
      {:else if u && u.state === "downloading"}Downloading and checking the update…
      {:else if u && u.state === "installing"}Installing — dsurf restarts in a moment.
      {:else if u && u.state === "current"}You are up to date.
      {:else if u}Could not check: {u.error}
      {/if}
    </span>
    {#if !a.update_ready}<button class="btn" onclick={check}>Check for updates</button>{/if}
  </Row>
  <Toggle key="auto_update" title="Update automatically" desc={a.auto_update_here
    ? "dsurf checks for a new version now and then, downloads it in the background, and installs it when you restart or quit."
    : "Works in the installed dsurf (the setup from the release page), not in a zip or a build from source."} />
  <Toggle key="global_launcher" title="Desktop launcher (Ctrl+Shift+Space)" desc="Opens dsurf's command bar from anywhere on the desktop: tabs, history, bookmarks, commands. Windows; applies after restarting dsurf." />
</div>
<div class="toolbar">
  <button class="btn" onclick={() => api("open_welcome")}>Show the welcome tour</button>
  <Confirm label="Reset all settings" ask="Click again to reset" onconfirm={() => api("pref_reset")} />
</div>
<p class="muted">dsurf's interface is inspired by Zen Browser; it is an independent project and not affiliated with Zen.</p>
