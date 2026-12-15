<script lang="ts">
  // The day's figures along the foot of the calm layout, each a real number
  // with somewhere to go: protection, time on the web or focus, tasks due.
  import Icon from "../lib/Icon.svelte";
  import { api } from "../lib/bridge";
  import { st, type Json } from "./state.svelte";

  const D = $derived(st.D);
  const sh = $derived(st.S && st.S.shields);
  const now = $derived(Math.floor(st.now.getTime() / 1000));
  const end = $derived(Math.floor(new Date(new Date(st.now).setHours(23, 59, 59)).getTime() / 1000));
  const dur = (s: number) => { const m = Math.round(s / 60); return m >= 60 ? `${Math.floor(m / 60)}h ${m % 60}m` : `${m}m`; };
  const due = $derived(D.tasks.filter((t: Json) => t.due && t.due <= end && t.due >= now).length);
  const late = $derived(D.tasks.filter((t: Json) => t.due && t.due < now).length);
</script>

<div class="sky-foot" id="sky-foot">
  {#if sh && sh.enabled !== false}
    <button class="sky-chip" onclick={() => api("open_settings", { pane: "privacy" })}>
      <Icon name="shield-check" cls="sm" /><span>Ads & trackers blocked</span><b>{String(sh.blocked_total || 0)}</b>
    </button>
  {/if}
  {#if D.focus.until > now}
    {@const left = D.focus.until - now}
    <button class="sky-chip" onclick={() => api("open_hub", { pane: "focus" })}>
      <Icon name="timer" cls="sm" /><span>Focus</span><b>{dur(left)} left</b>
      <i class="sky-bar"><i style:width="{Math.max(4, Math.min(100, 100 - (left / (25 * 60)) * 100))}%"></i></i>
    </button>
  {:else}
    <button class="sky-chip" onclick={() => api("open_hub", { pane: "focus" })}>
      <Icon name="timer" cls="sm" /><span>On the web</span><b>{dur(D.time || 0)}</b>
    </button>
  {/if}
  <button class="sky-chip" onclick={() => api("open_tasks")}>
    <Icon name="list-checks" cls="sm" /><span>Due today</span><b>{String(due)}</b>
    <span class="sky-sub">{late ? `${late} overdue` : "Nothing overdue"}</span>
  </button>
</div>
