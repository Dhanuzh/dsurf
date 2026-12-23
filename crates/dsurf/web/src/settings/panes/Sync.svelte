<script lang="ts">
  import Row from "../ui/Row.svelte";
  import TextPref from "../ui/TextPref.svelte";
  import { app } from "../state.svelte";
  import { api } from "../../lib/bridge";

  const sy = $derived(app.D.sync || {});
  const on = $derived(!!(app.D.prefs.sync_dir || "").trim());
  const when = $derived(sy.last ? new Date(sy.last * 1000).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" }) : "");
  // Sync passphrase: typed here, kept in the system keychain, never shown.
  let pass = $state("");
  let passField: HTMLInputElement;
  function encrypt() {
    if (pass.length < 8) { passField.focus(); return; }
    api("sync_passphrase", { text: pass });
    pass = "";
  }
</script>

<p class="lead">Keep bookmarks and settings the same on your computers. Pick a folder that a cloud drive (OneDrive, Dropbox, Google Drive) or a git repository already keeps in sync; dsurf writes dsurf-sync.json there and checks it every two minutes.</p>
<div class="group">
  <TextPref key="sync_dir" title="Sync folder" desc="Paste the folder's path. Empty = off." placeholder={"C:\\Users\\you\\OneDrive\\dsurf"} />
  {#if on}
    <Row title="Status" desc={sy.message ? `${sy.message}${when ? " (" + when + ")" : ""}` : "Not synced yet."} k="sync status now">
      <button class="btn" onclick={() => api("sync_now")}>Sync now</button>
    </Row>
  {/if}
</div>
<h2>End-to-end encryption</h2>
<div class="group">
  <Row title={sy.encrypted ? "Encrypted" : "Not encrypted"} k="sync encrypt encryption passphrase e2e end-to-end"
    desc={sy.encrypted
      ? "The sync file is encrypted with your passphrase (XChaCha20-Poly1305). Enter the same passphrase on your other computers. To stop encrypting, remove it on every computer."
      : "Encrypt the sync file so the cloud drive only stores ciphertext. Use the same passphrase on each computer; it stays in this computer's keychain."}>
    <input type="password" aria-label="Sync passphrase" autocomplete="new-password" placeholder={sy.encrypted ? "New passphrase" : "Passphrase (8+ characters)"}
      bind:value={pass} bind:this={passField} onkeydown={(e) => e.key === "Enter" && encrypt()} />
    <button class="btn primary" onclick={encrypt}>{sy.encrypted ? "Change" : "Encrypt"}</button>
    {#if sy.encrypted}<button class="btn" onclick={() => api("sync_passphrase", { text: "" })}>Remove</button>{/if}
  </Row>
</div>
<p class="muted">What travels: bookmarks, theme and accent, search engine, mods, boosts, shortcuts, agent site rules. Passwords, history and open tabs stay on each computer. If both computers changed bookmarks, they are merged and nothing is removed.</p>
