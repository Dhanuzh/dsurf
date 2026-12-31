<script lang="ts">
  import Row from "../ui/Row.svelte";
  import Toggle from "../ui/Toggle.svelte";
  import Seg from "../ui/Seg.svelte";
  import { app } from "../state.svelte";
  import { api, setPref } from "../../lib/bridge";
  import { words } from "../../lib/actions";
  import { onMount } from "svelte";

  // Camera, microphone, location, notifications… sites were allowed or blocked.
  onMount(() => api("site_permissions_get"));
  const MODES: [string, string][] = [["off", "Off"], ["standard", "Standard"], ["aggressive", "Aggressive"]];
  const keep = $derived((app.D.prefs.keep_cookies || []) as string[]);
  const dark = $derived((app.D.prefs.dark_sites || []) as string[]);
  const httpSites = $derived((app.D.prefs.http_sites || []) as string[]);
  let keepSite = $state("");
  function addKeep(e: Event) {
    e.preventDefault();
    const s = keepSite.trim();
    if (!s) return;
    setPref({ keep_cookies: [...keep, s] });
    keepSite = "";
  }
</script>

<h2>Safe browsing</h2>
<div class="group">
  <Toggle key="warn_sites" title="Warn about dangerous sites" desc="Asks before opening a site reported for stealing passwords or spreading harmful programs, or an address made to look like a well-known one. The lists are kept on this computer: the addresses you visit are not sent anywhere." />
  <Toggle key="https_first" title="Secure connection first" desc="Tries every address encrypted (https) first and asks before opening a site that cannot do that. Local addresses are left alone." />
  {#each httpSites as s (s)}
    <Row title={s} desc="Opened without encryption" k="http not secure site">
      <button class="btn" onclick={() => api("http_site_remove", { site: s })}>Ask again</button>
    </Row>
  {/each}
  <Row title="Private DNS" desc="Hides from your network which sites you look up. Windows does this for every app: open your connection there, then “DNS server assignment”, and turn on “DNS over HTTPS”." k="secure dns doh encrypted lookup private network">
    <button class="btn" onclick={() => api("dns_settings")}>Open Windows settings</button>
  </Row>
  <Row title="Forget a site" desc="Signs you out and removes its cookies, stored data, history, permissions and zoom. Open the site, then pick “Forget this site” in the command bar (Ctrl+K)." k="forget site clear cookies data delete" />
</div>
<h2>Shields</h2>
<div class="group">
  <Seg key="shields_default" title="Blocking for all sites" desc="Standard blocks ads and trackers; Aggressive also blocks first-party trackers and more scripts." options={MODES} />
</div>
<h2>Site settings</h2>
<div class="group">
  {#if !app.D.shields.enabled}<div class="empty">Shields are off for this run (--shields=off).</div>
  {:else if !app.D.shields.sites.length}<div class="empty">No site has its own setting. Change one from the shield button in the sidebar.</div>{/if}
  {#each app.D.shields.sites as s (s.host)}
    <div class="item-row" use:words={["shields site " + s.host, app.query]}>
      <span class="grow">{s.host}</span>
      <select aria-label={"Blocking on " + s.host} class="input" onchange={(e) => api("shields_set_host", { host: s.host, mode: e.currentTarget.value })}>
        {#each MODES as [v, l] (v)}<option value={v} selected={s.mode === v}>{l}</option>{/each}
      </select>
      <button class="btn" onclick={() => api("shields_set_host", { host: s.host, mode: "" })}>Remove</button>
    </div>
  {/each}
</div>
<h2>Site permissions</h2>
<div class="group" id="site-perms">
  {#if app.sitePerms === null}
    <Row title="Loading…" />
  {:else if !app.sitePerms.length}
    <Row title="No site has been allowed or blocked anything yet" desc="Sites ask when they want your camera, microphone, location or notifications; your answers show up here." />
  {:else}
    {#each app.sitePerms as p (p.origin + p.kind)}
      <Row title={p.origin.replace(/^https?:\/\//, "")} desc={p.kind[0].toUpperCase() + p.kind.slice(1)}>
        <select aria-label={p.kind + " for " + p.origin} class="input" onchange={(e) => api("site_permission_set", { origin: p.origin, kind: p.kind, state: e.currentTarget.value })}>
          {#each [["allow", "Allow"], ["block", "Block"], ["ask", "Ask again"]] as [v, t] (v)}<option value={v} selected={v === p.state}>{t}</option>{/each}
        </select>
      </Row>
    {/each}
  {/if}
</div>
<h2>Cookies</h2>
<div class="group">
  <Toggle key="clear_cookies_on_exit" title="Clear cookies when dsurf closes" desc="Signs you out of sites and forgets what they stored in cookies, except the sites below. If dsurf could not do it while closing (Alt+F4, shutdown), it does it as it next starts." />
  {#if app.D.prefs.clear_cookies_on_exit}
    <Row title="Keep cookies for" desc="These sites (and their subdomains) stay signed in." k="keep cookies sites signed in">
      <form class="keep-add" onsubmit={addKeep}>
        <input class="input" style="width: 200px" aria-label="Site to keep signed in" placeholder="github.com" bind:value={keepSite} />
        <button class="btn" type="submit">Add</button>
      </form>
    </Row>
    {#each keep as s (s)}
      <Row title={s} desc="Stays signed in" k="keep cookies site">
        <button class="btn" onclick={() => setPref({ keep_cookies: keep.filter((x) => x !== s) })}>Remove</button>
      </Row>
    {/each}
  {/if}
</div>
{#if dark.length}
  <h2>Dark sites</h2>
  <div class="group">
    {#each dark as s (s)}
      <Row title={s} desc="Shown dark by dsurf (command bar: Dark mode for this site)" k="dark mode site">
        <button class="btn" onclick={() => setPref({ dark_sites: dark.filter((x) => x !== s) })}>Remove</button>
      </Row>
    {/each}
  </div>
{/if}
<h2>History</h2>
<div class="group">
  <Row title="Clear history" desc="Forget pages visited in the last…" k="clear history forget browsing data">
    {#each [[1, "Hour"], [24, "Day"], [168, "Week"], [0, "Everything"]] as [h, t] (h)}
      <button class={h === 0 ? "btn danger" : "btn"} onclick={() => api("history_clear_range", { hours: h })}>{t}</button>
    {/each}
  </Row>
  <Toggle key="clear_history_on_exit" title="Clear history when dsurf closes" />
</div>

<style>
  .keep-add { display: flex; gap: var(--space-2, 8px); align-items: center; }
</style>
