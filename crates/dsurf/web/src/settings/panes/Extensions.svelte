<script lang="ts">
  import { app } from "../state.svelte";
  import { api } from "../../lib/bridge";
  import { icon, words } from "../../lib/actions";

  const X = $derived(app.D.extensions || { supported: false, list: [] });
  let text = $state("");
  // Well-known store extensions, one click away (their own store IDs: the
  // package's signature must match, so a wrong ID cannot install).
  const POPULAR: [string, string][] = [
    ["Bitwarden", "nngceckbapebfimnlniiiahkandclblb"],
    ["1Password", "aeblfdkhhhdcdjpifhhbdiojplfjncoa"],
    ["Dark Reader", "eimadpbcbfnmbkopoojfekhnkhdbieeh"],
    ["Vimium", "dbepggeogbaibhgnhhndojpepiihcmeb"],
    ["SponsorBlock", "mnjggcdmjocbbbhaepdhchncahnbgone"],
    ["Refined GitHub", "hlepfoohegkhhmjieoechaddaejaokhf"],
    ["Grammarly", "kbfnbcaeplbcioakkpcpgfkobkghlhen"],
  ];
  const popular = $derived(POPULAR.filter(([, id]) => !X.list.some((x: { id: string }) => x.id === id)));
</script>

{#if !X.supported}
  <p class="lead">Chrome extensions run on Windows, where dsurf uses Microsoft Edge WebView2. They are not available in a private window or on Linux.</p>
{:else}
  <p class="lead">Install extensions straight from the Chrome Web Store: open an extension's page there, copy the link, paste it here. dsurf downloads the package from Google, checks its signature, and Microsoft Edge WebView2 runs it. Most popular extensions work; ones that need APIs WebView2 lacks may not.</p>
  <form class="ext-add" onsubmit={(e) => { e.preventDefault(); if (text.trim()) api("ext_install", { text: text.trim() }); }}>
    <input class="input" placeholder="Chrome Web Store link, extension ID, or an unpacked extension folder" aria-label="Add an extension" spellcheck="false" bind:value={text} />
    <button class="btn primary" type="submit" disabled={!!X.busy}>{X.busy ? "Adding…" : "Add"}</button>
  </form>
  {#if X.busy}<p class="muted ext-busy">{X.busy}</p>{/if}
  <h2>Installed</h2>
  <div class="group">
    {#if !X.list.length}<div class="row empty-row">No extensions yet.</div>{/if}
    {#each X.list as x (x.id)}
      <div class="row ext-row" use:words={["extension " + x.name + " " + x.description, app.query]}>
        {#if x.icon}<span class="ext-ic"><img src={x.icon} alt="" /></span>{:else}<span class="ext-ic" use:icon={["puzzle-piece", "sm"]}></span>{/if}
        <div class="label">
          <div class="t">{x.name + (x.version ? `  ·  ${x.version}` : "")}</div>
          <div class="d">{x.description || (x.source === "folder" ? "Loaded from a folder" : "From the Chrome Web Store")}</div>
        </div>
        <div class="ctl">
          <button class="btn ghost" onclick={() => api("ext_options", { id: x.id })}>Options</button>
          <button class="btn danger" onclick={() => api("ext_remove", { id: x.id })}>Remove</button>
          <input class="switch" type="checkbox" checked={x.enabled} aria-label={(x.enabled ? "Turn off " : "Turn on ") + x.name}
            onchange={(e) => api("ext_enable", { id: x.id, on: e.currentTarget.checked })} />
        </div>
      </div>
    {/each}
  </div>
  {#if popular.length}
    <h2>Popular</h2>
    <div class="ext-popular">
      {#each popular as [name, id] (id)}
        <button class="btn" disabled={!!X.busy} onclick={() => api("ext_install", { text: id })}><span use:icon={["plus", "sm"]}></span>{name}</button>
      {/each}
    </div>
  {/if}
  <p class="muted">Privacy: an extension can read and change the pages it is allowed on. Installing contacts the Chrome Web Store (Google) for the package; after that, the extension's own updates and network use are its own. dsurf adds a toolbar button for extensions with a popup.</p>
{/if}
