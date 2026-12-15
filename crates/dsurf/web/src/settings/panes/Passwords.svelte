<script lang="ts">
  import Row from "../ui/Row.svelte";
  import Toggle from "../ui/Toggle.svelte";
  import { app } from "../state.svelte";
  import { api } from "../../lib/bridge";
  import { onMount } from "svelte";

  onMount(() => { if (!app.passwords) api("passwords_list"); });
  let file: HTMLInputElement;
  function picked() {
    const f = file.files && file.files[0];
    if (!f) return;
    f.text().then((t) => { api("passwords_import", { text: t }); file.value = ""; });
  }
  const never = $derived(app.D.prefs.passwords_never || []);
</script>

<p class="lead">Logins are kept in your system keychain. dsurf fills them by typing, so the page's scripts never get them from dsurf.</p>
<div class="group">
  <Toggle key="passwords_offer" title="Offer to save logins" desc="After you sign in, a card in the sidebar asks to save it." />
  <Row title="Import" desc="A CSV export from Chrome, Edge, Firefox, Bitwarden or 1Password (url, username, password). Chrome: Password Manager › Settings › Export passwords." k="import passwords csv chrome firefox bitwarden">
    <input type="file" accept=".csv,text/csv" hidden bind:this={file} onchange={picked} />
    <button class="btn" onclick={() => file.click()}>Import CSV…</button>
  </Row>
</div>
<h2>{app.passwords ? `Saved logins (${app.passwords.length})` : "Saved logins"}</h2>
{#if app.passwords && !app.passwords.length}
  <p class="muted">No saved logins yet.</p>
{:else}
  <div class="group">
    {#each app.passwords || [] as p (p.site + p.user)}
      <Row title={p.site} desc={p.user || "(no username)"} k="password login saved">
        <button class="btn" onclick={() => api("password_remove", { site: p.site })}>Remove</button>
      </Row>
    {/each}
  </div>
{/if}
{#if never.length}
  <h2>Never saved</h2>
  <div class="group">
    {#each never as site (site)}
      <Row title={site} desc="Never offer to save here." k="password never">
        <button class="btn" onclick={() => api("password_never_remove", { site })}>Allow again</button>
      </Row>
    {/each}
  </div>
{/if}
