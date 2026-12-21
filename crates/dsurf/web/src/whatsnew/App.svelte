<script lang="ts">
  // What's new: the newest version's notes up top, earlier ones folded.
  import Icon from "../lib/Icon.svelte";
  import Markdown from "../lib/Markdown.svelte";
  import { api } from "../lib/bridge";

  type Release = { version: string; date: string; body: string };
  let releases: Release[] = $state([]);
  let failed = $state(false);

  /** `## 0.0.18 (2026-12-20)` sections of the changelog. */
  function parse(md: string): Release[] {
    const out: Release[] = [];
    for (const part of md.split(/^## /m).slice(1)) {
      const nl = part.indexOf("\n");
      const head = (nl < 0 ? part : part.slice(0, nl)).trim();
      const m = /^v?([\w.\-]+)\s*(?:\(([^)]*)\))?/.exec(head);
      if (!m) continue;
      out.push({ version: m[1], date: m[2] || "", body: nl < 0 ? "" : part.slice(nl + 1).trim() });
    }
    return out;
  }

  // A newer dsurf already downloaded: its notes come first.
  let pending: { version: string; notes: string } | null = $state(null);
  fetch("update-notes.json")
    .then((r) => (r.ok ? r.json() : null))
    .then((j) => { if (j && j.version) pending = { version: j.version, notes: j.notes || "" }; })
    .catch(() => {});

  fetch("changelog.md")
    .then((r) => (r.ok ? r.text() : Promise.reject()))
    .then((t) => (releases = parse(t)))
    .catch(() => (failed = true));

  function when(d: string): string {
    const t = Date.parse(d);
    return Number.isNaN(t) ? d : new Date(t).toLocaleDateString(undefined, { day: "numeric", month: "long", year: "numeric" });
  }
  const latest = $derived(releases[0]);
  const earlier = $derived(releases.slice(1, 12));
  const allUrl = "https://github.com/Dhanuzh/dsurf/releases";
</script>

<svelte:document onkeydown={(e) => { if (e.key === "Escape") dsurfClosePage(api, true); }} />

<div class="grain"></div>
<header class="bar">
  <span class="logo"><Icon name="sparkle" /></span><span class="title">What's new</span>
  <span class="grow"></span>
  <button class="icon-btn" id="close" title="Close (Esc)" aria-label="Close" onclick={() => dsurfClosePage(api)}><Icon name="x" /></button>
</header>
<main class="wn">
  <div class="wn-inner">
    {#if pending}
      <section class="wn-card wn-pending anim-rise" id="pending" data-version={pending.version}>
        <div class="wn-kicker">Ready to install</div>
        <h2 class="wn-pending-h">dsurf {pending.version}</h2>
        <div class="muted">It installs when you quit dsurf, or now with a quick restart.</div>
        {#if pending.notes}<Markdown text={pending.notes} cls="wn-md" />{/if}
        <div class="wn-foot"><button class="btn" onclick={() => api("update_apply")}>Restart now</button></div>
      </section>
    {/if}
    {#if latest}
      <section class="wn-hero anim-rise" id="latest" data-version={latest.version}>
        <img class="wn-logo" src="logo.png" alt="" width="56" height="56" />
        <div>
          <div class="wn-kicker">You're on</div>
          <h1>dsurf {latest.version}</h1>
          {#if latest.date}<div class="muted">{when(latest.date)}</div>{/if}
        </div>
      </section>
      <article class="wn-card anim-rise"><Markdown text={latest.body} cls="wn-md" /></article>
      {#if earlier.length}
        <h2 class="wn-day">Earlier versions</h2>
        {#each earlier as r (r.version)}
          <details class="wn-card wn-old">
            <summary><span class="v">dsurf {r.version}</span>{#if r.date}<span class="muted">{when(r.date)}</span>{/if}<span class="chev"><Icon name="caret-down" cls="sm" /></span></summary>
            <Markdown text={r.body} cls="wn-md" />
          </details>
        {/each}
      {/if}
      <div class="wn-foot">
        <button class="btn ghost small" onclick={() => api("open_url", { url: allUrl, new_tab: true })}><Icon name="arrow-square-out" cls="sm" />All releases on GitHub</button>
      </div>
    {:else if failed}
      <div class="empty">The release notes could not be read.</div>
    {/if}
  </div>
</main>
