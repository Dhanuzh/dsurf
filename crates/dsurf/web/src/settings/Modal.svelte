<script lang="ts">
  import { app } from "./state.svelte";
  import { api } from "../lib/bridge";
  import { icon } from "../lib/actions";

  const close = () => (app.modal = null);
  // Mod editor fields (filled when the modal opens).
  let name = $state("");
  let desc = $state("");
  let css = $state("");
  let paste = $state("");
  // Plain (not $state): only read to focus the first field. Reactive, it made the
  // selftest flaky later on (WebView2 context menu and Glance timed out).
  // svelte-ignore non_reactive_update
  let card: HTMLDivElement;
  $effect(() => {
    const m = app.modal;
    if (m && m.kind === "mod") {
      name = m.mod ? m.mod.name : "";
      desc = m.mod ? m.mod.description : "";
      css = m.mod ? m.mod.css : "/* e.g. */\n.tab.active { font-weight: 600; }\n";
    }
    if (m && m.kind === "import-mods") paste = "";
    if (m) queueMicrotask(() => (card?.querySelector("input, textarea") as HTMLElement | null)?.focus());
  });
</script>

{#if app.modal}
  {@const m = app.modal}
  <div id="modal" role="dialog" aria-modal="true" tabindex="-1" onmousedown={(e) => { if (e.target === e.currentTarget) close(); }}>
    <div class="card" id="modal-card" bind:this={card}>
      {#if m.kind === "icon"}
        <div class="modal-head">
          <h3>Choose an icon</h3><span class="grow"></span>
          <button class="btn ghost" onclick={close}>Close</button>
        </div>
        <div class="icon-grid">
          {#each dsurfIcons.SPACE as n (n)}
            <button class="icon-cell" title={n.replace(/-/g, " ")} aria-pressed={m.current === "ph:" + n}
              use:icon={[n]} onclick={() => { const pick = m.pick; close(); pick("ph:" + n); }}></button>
          {/each}
        </div>
      {:else if m.kind === "mod"}
        <h2>{m.readOnly ? "Built-in mod" : m.mod ? "Edit mod" : "New mod"}</h2>
        <input class="input" placeholder="Mod name" readonly={m.readOnly} bind:value={name} />
        <input class="input" placeholder="What it does (optional)" readonly={m.readOnly} bind:value={desc} />
        <textarea class="input" spellcheck="false" readonly={m.readOnly} bind:value={css}></textarea>
        <div class="foot">
          <button class="btn" onclick={close}>{m.readOnly ? "Close" : "Cancel"}</button>
          {#if !m.readOnly}
            <button class="btn primary" onclick={() => { api("mod_save", { id: m.mod ? m.mod.id : "", name, description: desc, css }); close(); }}>Save</button>
          {/if}
        </div>
      {:else}
        <h2>Import mods</h2>
        <textarea class="input" placeholder="Paste a mods JSON export" bind:value={paste}></textarea>
        <div class="foot">
          <button class="btn" onclick={close}>Cancel</button>
          <button class="btn primary" onclick={() => { api("mods_import", { text: paste }); close(); }}>Import</button>
        </div>
      {/if}
    </div>
  </div>
{/if}
