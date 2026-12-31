<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import { api } from "../lib/bridge";
  import { held } from "./state.svelte";

  const h = $derived(held.h);
  let more = $state(false);
  const back = () => h && api("held_back", { id: h.id });
  const go = () => h && api("held_go", { id: h.id });
  let first: HTMLButtonElement | undefined = $state();
  $effect(() => first?.focus());
</script>

<svelte:window onkeydown={(e) => { if (e.key === "Escape") back(); }} />

{#if h}
  <main class="warn {h.kind}">
    <div class="mark"><Icon name={h.kind === "http" ? "lock-simple-open" : "warning"} /></div>
    {#if h.kind === "danger"}
      <h1>This site is reported as dangerous</h1>
      <p><b>{h.host}</b> is on a list of sites that steal passwords or spread harmful programs. dsurf did not open it.</p>
    {:else if h.kind === "look"}
      <h1>Is this really {h.real}?</h1>
      <p><b>{h.host}</b> looks like <b>{h.real}</b>, but it is a different site. Copies like this are often made to steal passwords.</p>
    {:else}
      <h1>{h.host} has no secure connection</h1>
      <p>dsurf tried the encrypted address first and it did not work. Without encryption, others on the network can read and change what you see and type here.</p>
    {/if}
    <div class="go">
      {#if h.kind === "look"}
        <button class="btn primary" bind:this={first} onclick={() => { api("navigate", { text: "https://" + h.real, new_tab: true }); back(); }}>Go to {h.real}</button>
        <button class="btn" onclick={back}>Go back</button>
      {:else}
        <button class="btn primary" bind:this={first} onclick={back}>Go back</button>
      {/if}
      {#if h.kind === "http"}
        <button class="btn" onclick={go}>Open anyway</button>
      {:else}
        <button class="btn quiet" aria-expanded={more} onclick={() => (more = !more)}>More</button>
      {/if}
    </div>
    {#if h.kind === "http"}
      <p class="fine">dsurf remembers your choice for this site (Settings › Privacy & Shields).</p>
    {:else if more}
      <p class="fine">Address: <span class="url">{h.url}</span></p>
      <p class="fine">Lists can be wrong. If you are sure about this site, you can open it until dsurf closes. <button class="link" onclick={go}>Open it anyway</button></p>
    {/if}
  </main>
{/if}

<style>
  .warn { max-width: 560px; margin: 0 auto; padding: 18vh 24px 48px; display: flex; flex-direction: column; gap: 14px; }
  .mark { width: 52px; height: 52px; border-radius: 50%; display: grid; place-items: center; background: rgba(229, 72, 77, .16); color: #ff6b70; }
  .http .mark { background: var(--hover); color: var(--icon); }
  .mark :global(.ic) { width: 26px; height: 26px; }
  h1 { font-size: 26px; font-weight: 650; letter-spacing: -.02em; margin: 6px 0 0; overflow-wrap: anywhere; }
  p { margin: 0; color: var(--text-2); line-height: 1.55; overflow-wrap: anywhere; }
  b { color: var(--text); font-weight: 600; }
  .go { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 8px; }
  .fine { font-size: .92em; color: var(--muted); }
  .url { user-select: text; }
  .link { background: none; border: 0; padding: 0; font: inherit; color: var(--text); text-decoration: underline; cursor: pointer; }
</style>
