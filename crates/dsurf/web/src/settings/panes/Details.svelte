<script lang="ts">
  // The user's own name and address, for "Fill in my details".
  import Row from "../ui/Row.svelte";
  import { app } from "../state.svelte";
  import { setPref } from "../../lib/bridge";

  const FIELDS: [string, string, string][] = [
    ["name", "Full name", "name"], ["email", "Email", "email"], ["phone", "Phone", "tel"], ["company", "Company", "organization"],
    ["street", "Street and number", "address-line1"], ["street2", "Flat, floor, landmark", "address-line2"], ["city", "City", "address-level2"],
    ["state", "State", "address-level1"], ["zip", "Postal code", "postal-code"], ["country", "Country", "country-name"],
  ];
  const me = $derived((app.D.prefs.details || {}) as Record<string, string>);
  const any = $derived(Object.values(me).some(Boolean));
</script>

<p class="lead">Right-click in a form field and pick “Fill in my details”, or use the command bar (Ctrl+K). Only empty fields you can see are filled, and only when you ask.</p>
<div class="group">
  {#each FIELDS as [k, title] (k)}
    <Row {title} k="autofill form address details">
      <input class="input" style="width: 280px" aria-label={title} autocomplete="off" value={me[k] || ""}
        onchange={(e) => setPref({ details: { ...me, [k]: e.currentTarget.value.trim() } })} />
    </Row>
  {/each}
</div>
<p class="muted">Kept on this computer, in dsurf's settings file, without encryption. Not part of Sync. Do not put card numbers here.</p>
{#if any}<button class="btn" onclick={() => setPref({ details: {} })}>Clear all</button>{/if}
