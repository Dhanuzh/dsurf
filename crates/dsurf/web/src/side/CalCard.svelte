<script lang="ts">
  // Today's next meetings above the quick buttons (subscribed ICS calendars).
  import Icon from "../lib/Icon.svelte";
  import { api } from "../lib/bridge";
  import { sd, type Json } from "./state.svelte";

  const view = $derived.by(() => {
    void sd.clock;
    const now = Date.now();
    const d0 = new Date(); d0.setHours(0, 0, 0, 0);
    const d1 = new Date(d0); d1.setDate(d1.getDate() + 1);
    const d2 = new Date(d1); d2.setDate(d2.getDate() + 1);
    const today = dsurfCal.between(sd.cals, d0.getTime(), d1.getTime());
    const left = today.filter((o: Json) => !o.allDay && o.end > now);
    return {
      now, day: d0.toLocaleDateString(undefined, { weekday: "short", month: "short", day: "numeric" }),
      allDay: today.filter((o: Json) => o.allDay), left,
      next: left.length ? null : dsurfCal.between(sd.cals, d1.getTime(), d2.getTime()).find((o: Json) => !o.allDay),
      err: sd.cals.find((c: Json) => c.error),
    };
  });
</script>

{#snippet row(o: Json, lbl: string)}
  {@const soon = dsurfCal.soon(o, view.now)}
  <div class="cal-ev" class:now={o.start <= view.now && view.now < o.end} role="button" tabindex="-1" onclick={() => api("open_calendar")} onkeydown={() => {}}>
    <span class="cal-bar" style:background={o.cal.color}></span>
    <div class="cal-txt"><b title={o.title + (o.location ? ` · ${o.location}` : "")}>{o.title}</b><small>{(lbl ? lbl + " " : "") + dsurfCal.span(o) + (soon ? ` · ${soon}` : "")}</small></div>
    {#if o.link && o.start - view.now < 15 * 60e3 && o.end > view.now}<button class="cal-join" title="What you have about it: notes, pages and tasks" onclick={(e) => { e.stopPropagation(); api("recall_open", { text: o.title }); }}>Prepare</button><button class="cal-join" title={o.link} onclick={(e) => { e.stopPropagation(); api("meeting_join", dsurfCal.join(o)); }}>Join</button>{/if}
  </div>
{/snippet}

<button class="cal-head" title="Open the calendar" onclick={() => api("open_calendar")}><Icon name="calendar-blank" cls="sm" /><span>Today</span><span class="muted">{view.day}</span>{#if view.err}<span class="cal-warn" title="{view.err.name}: {view.err.error}">!</span>{/if}</button>
{#if view.allDay.length}{@const all = view.allDay.map((o: Json) => o.title).join(" · ")}<div class="cal-allday" title={all}>{all}</div>{/if}
{#each view.left.slice(0, 3) as o, i (i)}{@render row(o, "")}{/each}
{#if view.left.length > 3}<div class="cal-more">+{view.left.length - 3} more today</div>{/if}
{#if !view.left.length}
  <div class="cal-more">No more meetings today</div>
  {#if view.next}{@render row(view.next, "Tomorrow")}{/if}
{/if}
