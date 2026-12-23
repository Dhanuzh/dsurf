<script lang="ts">
  import Row from "../ui/Row.svelte";
  import { app, toast } from "../state.svelte";
  import { api, apiParts } from "../../lib/bridge";
  import { icon, words } from "../../lib/actions";
  import { onMount } from "svelte";

  const BROWSER_ICON: Record<string, string> = { chrome: "google-chrome-logo", chromium: "google-chrome-logo", helium: "google-chrome-logo", brave: "shield-check",
    edge: "browser", firefox: "globe-simple", zen: "circle-half", floorp: "globe-simple", librewolf: "globe-simple", waterfox: "globe-simple",
    arc: "browsers", dia: "browsers", vivaldi: "browsers", opera: "browsers", "opera-gx": "game-controller", safari: "compass", comet: "sparkle" };
  const I = app.imp;
  function scan() { I.scanning = true; api("import_scan"); }
  onMount(() => { if (!I.sources && !I.scanning) scan(); });

  const ws = $derived(app.S && (app.S.workspaces || []).find((w: { id: unknown }) => w.id === app.S.current));
  const into = $derived(ws && ws.profile ? (app.S.profiles || []).find((p: { id: string }) => p.id === ws.profile) : null);
  const src = $derived(I.sources ? I.sources.find((x) => x.id === I.sel) : null);
  const prof = $derived(src ? src.profiles.find((p: { id: string }) => p.id === I.profile) || src.profiles[0] : null);
  const failed = $derived(!!(I.result && I.result.errors && I.result.errors.length && !(I.result.bookmarks || I.result.history || I.result.essentials)));
  function run() {
    I.running = true;
    I.result = null;
    api("import_run", { browser: src.id, profile: prof ? prof.id : "", ...I.what });
  }
  // The weekly backup: a folder and a password, then nothing to do.
  const wk = $derived(app.D.prefs);
  let dir = $state(app.D.prefs.backup_dir || "");
  let weekPass = $state("");
  let dirField: HTMLInputElement;
  const last = $derived(wk.backup_at ? new Date(wk.backup_at * 1000).toLocaleString(undefined, { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" }) : "");
  function weekly() {
    if (!dir.trim() || (!wk.backup_dir && !weekPass)) return;
    api("backup_weekly_on", { dir, password: weekPass });
    weekPass = "";
  }
  let backupFile: HTMLInputElement;
  function restorePicked() {
    const f = backupFile.files && backupFile.files[0];
    if (!f) return;
    f.text().then((t) => {
      backupFile.value = "";
      let locked = false;
      try { locked = JSON.parse(t).dsurf_backup === 2; } catch { /* dsurf says what is wrong with it */ }
      // An encrypted one asks for its password first.
      if (locked) { waiting = t; openPass = ""; }
      else { waiting = ""; restore(t, ""); }
    });
  }
  function restore(text: string, password: string) {
    apiParts("backup_part", text, { password }).catch(() => toast("Could not read the backup file"));
  }
  // An encrypted backup waiting for its password.
  let waiting = $state.raw("");
  let openPass = $state("");
  let newPass = $state("");
  function backUp() {
    if (newPass && newPass.length < 8) { toast("Use at least 8 characters"); return; }
    api("backup_export", { text: newPass });
    newPass = "";
  }
</script>

<p class="lead">Bring your bookmarks, history and pinned sites from the browser you used before. They go into {into ? `the “${into.name}” profile` : "the default profile"} (the profile of the current space). Passwords and cookies are never read.</p>
{#if !I.sources}
  <div class="group pad"><div class="spin-row">Looking for browsers on this computer…</div></div>
{:else if !I.sources.length}
  <div class="group">
    <Row title="No other browsers found" desc="dsurf looks in the usual places for Chrome, Edge, Brave, Firefox, Zen, Arc, Vivaldi, Opera and more.">
      <button class="btn" onclick={() => { I.sources = null; scan(); }}>Look again</button>
    </Row>
  </div>
{:else}
  <h2>Found on this computer</h2>
  <div class="browsers">
    {#each I.sources as s (s.id)}
      <button class="browser-card" aria-pressed={I.sel === s.id} use:words={["import " + s.name, app.query]}
        onclick={() => { I.sel = s.id; I.profile = s.profiles[0] ? s.profiles[0].id : ""; I.result = null; }}>
        <span class="bic" use:icon={[BROWSER_ICON[s.id] || "browser", "lg"]}></span>
        <span class="bn">{s.name}</span>
        <span class="bp">{s.profiles.length} profile{s.profiles.length === 1 ? "" : "s"}</span>
      </button>
    {/each}
  </div>
  {#if src}
    <h2>{src.name}</h2>
    <div class="group">
      {#if src.profiles.length > 1}
        <Row title="Profile" desc={`Which ${src.name} profile to import from.`}>
          <select aria-label="Profile to import from" class="input" onchange={(e) => (I.profile = e.currentTarget.value)}>
            {#each src.profiles as p (p.id)}<option value={p.id} selected={p.id === I.profile}>{p.name}</option>{/each}
          </select>
        </Row>
      {/if}
      {#each [
        ["bookmarks", "Bookmarks", "Kept in a folder “Imported from " + src.name + "” in the Library; searchable from the address bar."],
        ["history", "History", "The last six months of visited pages."],
        ["essentials", "Pinned sites", "Sites pinned at the top of " + src.name + "'s sidebar become your Essentials."],
        ["spaces", "Spaces", "Each of " + src.name + "'s spaces becomes a space here, with its pinned tabs (asleep until you open them)."],
      ] as [key, title, desc] (key)}
        {#if prof && prof[key]}
          <Row {title} {desc}>
            <input class="switch" type="checkbox" aria-label={title} checked={I.what[key]} onchange={(e) => (I.what[key] = e.currentTarget.checked)} />
          </Row>
        {/if}
      {/each}
      <Row desc={src.id === "safari" ? "Safari needs Full Disk Access for dsurf." : "If the browser is open and the import says it is in use, close it and try again."}>
        <button class="btn primary" disabled={I.running} onclick={run}>{I.running ? "Importing…" : `Import from ${src.name}`}</button>
      </Row>
    </div>
  {/if}
{/if}
{#if I.result}
  {@const r = I.result}
  <div class="group pad result">
    <div class="res-head"><span use:icon={[failed ? "warning" : "check-circle", "lg"]}></span><span>Imported from {r.browser}</span></div>
    <div class="stats">
      {#each [[r.bookmarks, "bookmarks"], [r.history, "history pages"], [r.essentials, "essentials"], ...(r.spaces ? [[r.spaces, "spaces"]] : [])] as [n, t] (t)}
        <div class="stat"><b>{String(n || 0)}</b><span>{t}</span></div>
      {/each}
    </div>
    {#each r.errors || [] as e (e)}<div class="err">{e}</div>{/each}
    {#if r.partial}<div class="muted">Very large bookmark collection: the first 50,000 were imported.</div>{/if}
    <button class="btn" onclick={() => api("open_library")}>Open Library</button>
  </div>
{/if}

<h2>Back up dsurf</h2>
<div class="group">
  <Row title="Back up everything" desc="Settings, bookmarks, spaces and open tabs, notes, tasks, saved tabs, chats and history in one file in your download folder. Passwords are not included: they stay in your system keychain. With a password here the file is encrypted; without that password nobody, dsurf included, can open it." k="backup export everything settings bookmarks encrypt password">
    <input class="input" type="password" autocomplete="new-password" aria-label="Backup password (optional)" placeholder="Password (optional)" bind:value={newPass} onkeydown={(e) => e.key === "Enter" && backUp()} />
    <button class="btn" onclick={backUp}>Back up…</button>
  </Row>
  <Row title="Every week, by itself" k="automatic weekly backup folder password schedule"
    desc={wk.backup_dir
      ? wk.backup_error ? `The last one failed: ${wk.backup_error}. dsurf tries again every hour.` : app.D.backup_running ? "Writing a backup…" : last ? `On. Last backup ${last}, checked. The last 5 are kept.` : "On."
      : "An encrypted copy in a folder you choose (one a cloud drive keeps is best); the last 5 are kept. Without the password nobody can open them, so keep it somewhere safe."}>
    {#if wk.backup_dir}
      <button class="btn" disabled={app.D.backup_running} onclick={() => api("backup_weekly_now")}>Back up now</button>
      <button class="btn" onclick={() => { dirField.focus(); api("backup_weekly_off"); }}>Turn off</button>
    {/if}
  </Row>
  <Row title={wk.backup_dir ? "Weekly backup folder" : ""} desc={wk.backup_dir ? "Leave the password empty to keep the one you set." : ""} k="automatic weekly backup folder password schedule">
    <input class="input" aria-label="Backup folder" placeholder={"C:\\Users\\you\\OneDrive\\dsurf backups"} bind:value={dir} bind:this={dirField} onkeydown={(e) => e.key === "Enter" && weekly()} />
    <input class="input" type="password" autocomplete="new-password" aria-label="Weekly backup password" placeholder={wk.backup_dir ? "New password" : "Password (8+ characters)"} bind:value={weekPass} onkeydown={(e) => e.key === "Enter" && weekly()} />
    <button class="btn" class:primary={!wk.backup_dir} disabled={!dir.trim() || (!wk.backup_dir && !weekPass)} onclick={weekly}>{wk.backup_dir ? "Save" : "Turn on"}</button>
  </Row>
  <Row title="Restore a backup" desc="Puts a dsurf backup file back. It takes effect when dsurf next starts, and replaces what is there now. Notes you have now stay: one the backup changes keeps its text under Version history." k="restore backup import everything">
    <input type="file" accept=".json,application/json" hidden bind:this={backupFile} onchange={restorePicked} />
    <button class="btn" onclick={() => backupFile.click()}>Restore…</button>
  </Row>
  {#if waiting}
    <Row title="This backup is encrypted" desc="Enter the password it was made with." k="restore backup password">
      <input class="input" type="password" autocomplete="off" aria-label="Backup password" placeholder="Backup password" bind:value={openPass} onkeydown={(e) => e.key === "Enter" && openPass && restore(waiting, openPass)} />
      <button class="btn primary" disabled={!openPass} onclick={() => restore(waiting, openPass)}>Open</button>
      <button class="btn" onclick={() => { waiting = ""; openPass = ""; }}>Cancel</button>
    </Row>
  {/if}
</div>
