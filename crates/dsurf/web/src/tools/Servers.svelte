<script lang="ts">
  // The development servers on this computer: what runs on which port, for
  // which project; open or stop one.
  import Icon from "../lib/Icon.svelte";
  import { api } from "../lib/bridge";
  import { page, type Json } from "./state.svelte";
  const list = $derived<Json[] | null>(page.servers);
  let asking = $state(0);
  const project = (s: Json) => s.space || (s.folder || "").split("/").filter(Boolean).pop() || "";
</script>

<main class="dayview">
  <h1>Local servers</h1>
  <p class="dv-lead">Programs on this computer that serve a site you work on.</p>
  <section>
    {#if !list}<div class="dv-none">Looking…</div>
    {:else}
      {#each list as s (s.port)}
        <div class="dv-line" title={s.folder}>
          <b>localhost:{s.port}</b><span class="dv-text">{project(s)}</span>
          <span class="dv-end">{s.name.replace(/\.exe$/i, "")}{s.wsl ? " · WSL" : ""}</span>
          {#if asking === s.port}
            <button class="btn small" onclick={() => { api("server_stop", { port: s.port }); asking = 0; }}>Stop it</button>
            <button class="btn small" onclick={() => (asking = 0)}>Keep</button>
          {:else}
            <button class="btn small" onclick={() => api("open_url", { url: `http://localhost:${s.port}/`, new_tab: true })}>Open</button>
            <button class="btn small" aria-label={`Stop the server on port ${s.port}`} onclick={() => (asking = s.port)}>Stop</button>
          {/if}
        </div>
      {:else}<div class="dv-none">No development server is running. Start one in your project (for example: npm run dev), then look again.</div>{/each}
    {/if}
    <div class="dv-btns"><button class="btn small" onclick={() => { page.servers = null; api("servers_scan"); }}><Icon name="arrow-clockwise" cls="sm" />Look again</button></div>
  </section>
</main>
{#if page.toast}<div class="toast" role="status">{page.toast}</div>{/if}
