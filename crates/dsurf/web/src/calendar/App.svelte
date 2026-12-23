<script lang="ts">
  // dsurf Calendar page: the subscribed ICS calendars (add, rename, recolour,
  // remove) and an agenda of the next 30 days. dsurf fetches the links and
  // sends them through dsurf.calendar(data); cal.js reads them.
  import { onMount } from "svelte";
  import Icon from "../lib/Icon.svelte";
  import { api, setPref } from "../lib/bridge";
  import { cal, type Json } from "./state.svelte";

  const DAYS_AHEAD = 30;
  let url = $state("");
  let name = $state("");
  let urlField: HTMLInputElement;
  let tick = $state(0);

  function ago(secs: number) {
    if (!secs) return "not fetched yet";
    const m = Math.round((Date.now() / 1000 - secs) / 60);
    return m < 1 ? "updated just now" : m < 60 ? `updated ${m} min ago` : `updated ${new Date(secs * 1000).toLocaleString(undefined, { hour: "numeric", minute: "2-digit", month: "short", day: "numeric" })}`;
  }
  function dayLabel(d: Date) {
    const today = new Date(); today.setHours(0, 0, 0, 0);
    const diff = Math.round((d.getTime() - today.getTime()) / 86400e3);
    if (diff === 0) return "Today";
    if (diff === 1) return "Tomorrow";
    return d.toLocaleDateString(undefined, { weekday: "long" });
  }
  // The next 30 days that have events (today and tomorrow always show).
  const days = $derived.by(() => {
    void tick;
    const cals = cal.list;
    if (!cals.length) return [];
    const start = new Date(); start.setHours(0, 0, 0, 0);
    const end = new Date(start); end.setDate(end.getDate() + DAYS_AHEAD);
    const all = dsurfCal.between(cals, start.getTime(), end.getTime());
    const out: { i: number; d0: Date; evs: Json[] }[] = [];
    for (let i = 0; i < DAYS_AHEAD; i++) {
      const d0 = new Date(start); d0.setDate(d0.getDate() + i);
      const d1 = new Date(d0); d1.setDate(d1.getDate() + 1);
      const evs = all.filter((o) => (o.start < d1.getTime() && o.end > d0.getTime()) || (o.start === o.end && o.start >= d0.getTime() && o.start < d1.getTime()));
      if (!evs.length && i > 1) continue;
      out.push({ i, d0, evs });
    }
    return out;
  });
  const now = $derived((void tick, Date.now()));
  function add() {
    if (!url.trim()) { urlField.focus(); return; }
    api("calendar_add", { url: url.trim(), name: name.trim() });
    url = ""; name = "";
  }
  onMount(() => {
    const t = setInterval(() => tick++, 60e3);
    return () => clearInterval(t);
  });
</script>

<svelte:document onkeydown={(e) => { if (e.key === "Escape" && !(e.target as Element).matches("input")) dsurfClosePage(api, true); }} />

<div class="grain"></div>
<header class="bar">
  <span class="logo"><Icon name="calendar-blank" /></span><span class="title">Calendar</span>
  <span class="grow"></span>
  <button class="btn small" id="refresh" title="Fetch the calendars again" onclick={() => api("calendar_refresh")}><Icon name="arrows-clockwise" cls="sm" /> Refresh</button>
  <button class="icon-btn" id="close" title="Close (Esc)" aria-label="Close" onclick={() => dsurfClosePage(api)}><Icon name="x" /></button>
</header>
<div class="cal">
  <aside class="cal-side" aria-label="Calendars">
    <h2>Calendars</h2>
    <div id="cals">
      {#if !cal.list.length}<div class="nothing">No calendars yet.</div>{/if}
      {#each cal.list as c (c.id)}
        <div class="cal-item">
          <input class="dot" type="color" value={c.color || "#4f8cff"} title="Colour" style:background={c.color} style:appearance="none" style:-webkit-appearance="none"
            onchange={(e) => api("calendar_update", { id: c.id, color: e.currentTarget.value })} />
          <div class="nm">
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <b title="Double-click to rename" ondblclick={() => { const n = prompt("Calendar name", c.name); if (n && n.trim()) api("calendar_update", { id: c.id, name: n.trim() }); }}>{c.name}</b>
            <small class={c.error ? "err" : ""}>{c.error ? `Could not update: ${c.error}` : ago(c.fetched)}</small>
          </div>
          <button class="icon-btn" title="Remove {c.name}" aria-label="Remove {c.name}"
            onclick={(e) => { e.stopPropagation(); if (confirm(`Remove the calendar "${c.name}"?`)) api("calendar_remove", { id: c.id }); }}><Icon name="trash" cls="sm" /></button>
        </div>
      {/each}
    </div>
    <div class="cal-remind">
      <label for="remind">Remind me before a meeting</label>
      <select id="remind" class="input" onchange={(e) => setPref({ meeting_notice: Number(e.currentTarget.value) })}>
        {#each [[0, "Off"], [1, "1 minute"], [5, "5 minutes"], [10, "10 minutes"]] as [v, label] (v)}
          <option value={v} selected={v === cal.notice}>{label}</option>
        {/each}
      </select>
      <p>For meetings with a link. The reminder shows in the sidebar with a Join button.</p>
    </div>
    <div class="cal-add">
      <b>Add a calendar</b>
      <p>Paste its ICS link. Outlook: Settings › Calendar › Shared calendars › Publish, copy the ICS link. Google: calendar settings › Secret address in iCal format. iCloud: share as public calendar.</p>
      <input id="url" class="input" placeholder="https://… or webcal://…" spellcheck="false" aria-label="Calendar link" bind:this={urlField} bind:value={url}
        onkeydown={(e) => { if (e.key === "Enter") add(); }} />
      <div class="row"><input id="name" class="input" placeholder="Name (optional)" spellcheck="false" aria-label="Calendar name" bind:value={name}
        onkeydown={(e) => { if (e.key === "Enter") add(); }} /><button class="btn primary small" id="add" onclick={add}>Add</button></div>
    </div>
  </aside>
  <main class="cal-main" id="agenda" aria-label="Agenda">
    {#if !cal.list.length}
      <div class="big-empty">
        <div class="e-ic"><Icon name="calendar-blank" /></div>
        <div class="e-t">Your calendar, next to your tabs</div>
        <div class="e-d">Add a calendar link on the left. Today's meetings then show in the sidebar, with a Join button when one starts.</div>
      </div>
    {/if}
    {#each days as day (day.i)}
      <section class="cal-day" class:today={day.i === 0}>
        <h3>{dayLabel(day.d0)}<span class="muted">{day.d0.toLocaleDateString(undefined, { month: "long", day: "numeric" })}</span></h3>
        {#if !day.evs.length}<div class="nothing">Nothing planned.</div>{/if}
        {#each day.evs as o, k (k)}
          {@const where = o.location && !/^https?:\/\//.test(o.location) ? o.location : ""}
          <div class="ev" class:past={o.end <= now && !o.allDay} class:now={o.start <= now && now < o.end && !o.allDay} class:free={o.free}>
            <span class="bar" style:background={o.cal.color}></span><span class="tm">{dsurfCal.span(o)}</span>
            <div class="tt"><b>{o.title}</b>{#if where}<small>{where}</small>{/if}</div>
            {#if o.link}
              <button class="btn small" class:primary={o.start - now < 10 * 60e3 && o.end > now} title={o.link}
                onclick={() => api("open_url", { url: o.link, new_tab: true })}><Icon name="camera" cls="sm" /> Join</button>
            {:else if o.url}
              <button class="icon-btn" title="Open the event's link" aria-label="Open the event's link"
                onclick={(e) => { e.stopPropagation(); api("open_url", { url: o.url, new_tab: true }); }}><Icon name="link-simple" cls="sm" /></button>
            {:else}<span></span>{/if}
          </div>
        {/each}
      </section>
    {/each}
  </main>
</div>
<div id="toast" hidden={!cal.toast} role="status">{cal.toast}</div>
