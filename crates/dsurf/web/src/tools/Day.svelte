<script lang="ts">
  // The day in one page: what got done, where the time went, what is still
  // open, and how tomorrow starts.
  import Icon from "../lib/Icon.svelte";
  import Fav from "../lib/Fav.svelte";
  import { api } from "../lib/bridge";
  import { page, type Json } from "./state.svelte";

  const midnight = (n: number) => { const d = new Date(); d.setHours(0, 0, 0, 0); d.setDate(d.getDate() + n); return d.getTime(); };
  const today = midnight(0), tomorrow = midnight(1), after = midnight(2);
  const d = $derived(page.day);
  const done = $derived<Json[]>((d?.done || []).filter((t: Json) => t.at * 1000 >= today));
  const late = $derived<Json[]>((d?.due || []).filter((t: Json) => t.due * 1000 < tomorrow));
  const next = $derived<Json[]>((d?.due || []).filter((t: Json) => t.due * 1000 >= tomorrow && t.due * 1000 < after));
  const tabs = $derived<Json[]>(d?.tabs || []);
  const met = $derived<Json[]>(typeof dsurfCal === "undefined" ? [] : dsurfCal.between(page.cals, today, Date.now()).filter((o: Json) => !o.allDay && !o.free));
  const morning = $derived<Json[]>(typeof dsurfCal === "undefined" ? [] : dsurfCal.between(page.cals, tomorrow, after).filter((o: Json) => !o.allDay && !o.free && o.start >= tomorrow));
  const span = (s: number) => (s >= 3600 ? `${Math.floor(s / 3600)} h ${Math.floor((s % 3600) / 60)} min` : `${Math.round(s / 60)} min`);
  const count = (n: number, one: string, many = one + "s") => `${n} ${n === 1 ? one : many}`;
  let all = $state(false);
</script>

<main class="dayview">
  <h1>Your day</h1>
  <p class="dv-lead">{new Date().toLocaleDateString(undefined, { weekday: "long", day: "numeric", month: "long" })}{#if d}{" · "}{count(done.length, "task")} done{#if met.length}{" · "}{count(met.length, "meeting")}{/if}{#if d.time?.total}{" · "}{span(d.time.total)} in the browser{/if}{/if}</p>
  {#if d}
    <section>
      <h2><Icon name="check-square" cls="sm" />Done today</h2>
      {#each done as t, i (i)}<div class="dv-line">{t.text}<span class="dv-end">{new Date(t.at * 1000).toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" })}</span></div>{:else}<div class="dv-none">No task ticked off today.</div>{/each}
    </section>
    {#if late.length}
      <section>
        <h2><Icon name="clock-counter-clockwise" cls="sm" />Still due</h2>
        {#each late as t, i (i)}<div class="dv-line">{t.text}</div>{/each}
        <button class="btn small" onclick={() => api("open_tasks")}>Open Tasks</button>
      </section>
    {/if}
    <section>
      <h2><Icon name="calendar-blank" cls="sm" />Tomorrow</h2>
      {#if morning.length}<div class="dv-line"><b>First: {morning[0].title}</b><span class="dv-end">{dsurfCal.span(morning[0])}</span></div>
        {#each morning.slice(1) as o, i (i)}<div class="dv-line">{o.title}<span class="dv-end">{dsurfCal.span(o)}</span></div>{/each}
      {:else}<div class="dv-none">{page.cals.length ? "No meetings tomorrow." : "Add a calendar to see tomorrow's first meeting here."}</div>{/if}
      {#each next as t, i (i)}<div class="dv-line">{t.text}<span class="dv-end">task</span></div>{/each}
    </section>
    <section>
      <h2><Icon name="browsers" cls="sm" />{count(tabs.length, "tab")} still open</h2>
      {#each all ? tabs : tabs.slice(0, 8) as t (t.id)}
        <button class="dv-line dv-tab" onclick={() => api("find_tabs_go", { tab: t.id, text: "" })}><Fav url={t.url} /><span class="dv-text">{t.title || t.url}</span><span class="dv-end">{t.space}</span></button>
      {/each}
      <div class="dv-btns">
        {#if tabs.length > 8}<button class="btn small" onclick={() => (all = !all)}>{all ? "Show fewer" : `Show all ${tabs.length}`}</button>{/if}
        {#if tabs.length}<button class="btn small" onclick={() => api("tabset_save")}>Save and close this space's tabs…</button>{/if}
      </div>
    </section>
    {#if d.time?.today?.length}
      <section>
        <h2><Icon name="globe" cls="sm" />Where the time went</h2>
        {#each d.time.today.slice(0, 6) as s (s.host)}<div class="dv-line">{s.host}<span class="dv-end">{span(s.secs)}</span></div>{/each}
      </section>
    {/if}
  {/if}
</main>
{#if page.toast}<div class="toast" role="status">{page.toast}</div>{/if}

<style>
  .dayview { max-width: 640px; margin: 0 auto; padding: 48px 24px 96px; }
  h1 { font-size: 30px; letter-spacing: -.02em; margin: 0; }
  .dv-lead { color: var(--muted); margin: 6px 0 26px; }
  section { margin: 0 0 26px; }
  h2 { display: flex; align-items: center; gap: 8px; font-size: var(--t-title); font-weight: 600; margin: 0 0 6px; }
  .dv-line { display: flex; align-items: center; gap: 10px; width: 100%; padding: 8px 10px; border: 0; border-bottom: 1px solid var(--border); background: none; color: var(--text); font: inherit; text-align: left; overflow-wrap: anywhere; }
  .dv-tab { cursor: pointer; } .dv-tab:hover { background: var(--hover); }
  .dv-text { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .dv-end { margin-left: auto; flex: none; color: var(--muted); font-size: var(--t-label); }
  .dv-none { padding: 8px 10px; color: var(--muted); }
  .dv-btns { display: flex; gap: 8px; margin-top: 10px; } section > .btn { margin-top: 10px; }
  .dv-line :global(.fav) { width: 16px; height: 16px; flex: none; display: grid; place-items: center; } .dv-line :global(.fav img) { width: 16px; height: 16px; }
</style>
