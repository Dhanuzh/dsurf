<script lang="ts">
  // What the project should remember: plain files dcode-ai reads and writes too.
  import { untrack } from "svelte";
  import { api } from "../lib/bridge";
  import { page } from "./state.svelte";

  const PARTS: [string, string, string][] = [
    ["notes", "Notes", "How it is built, where things are, what to watch out for"],
    ["tasks", "Tasks", "- [ ] What is next"],
    ["decisions", "Decisions", "What was decided, and why"],
  ];
  let text = $state<Record<string, string>>({});
  // What the files held when they were read.
  let was: Record<string, string> = {};
  let folder = "";
  let timers: Record<string, number> = {};
  // Sent, and no answer yet: the next save waits for it.
  let busy: Record<string, boolean> = {};
  $effect(() => {
    const d = page.project;
    if (!d) return;
    untrack(() => {
      const other = d.folder !== folder;
      for (const [k] of PARTS) {
        const mine = text[k], now = d.files[k] as string;
        // Typed here and changed elsewhere: both are kept.
        if (!other && d.merge && mine !== undefined && mine !== was[k] && now !== was[k]) text[k] = now.trimEnd() + "\n\n" + mine;
        else if (other || mine === undefined || mine === was[k]) text[k] = now;
        was[k] = now;
        busy[k] = false;
        if (text[k] !== now) typed(k);
      }
      folder = d.folder;
    });
  });
  function save(k: string) {
    clearTimeout(timers[k]);
    if (busy[k] || text[k] === was[k]) return;
    busy[k] = true;
    api("project_save", { folder, file: k, was: was[k], text: text[k] });
  }
  function typed(k: string) { clearTimeout(timers[k]); timers[k] = window.setTimeout(() => save(k), 800); }
</script>

<svelte:window onfocus={() => { if (!PARTS.some(([k]) => busy[k])) api("project_ready"); }} onblur={() => PARTS.forEach(([k]) => save(k))} />
<main class="dayview project">
  <h1>Project</h1>
  {#if page.project?.ok}
    <p class="dv-lead">{page.project.folder} · plain files in .dcode-ai/project that dcode-ai reads and writes too</p>
    {#each PARTS as [k, name, hint] (k)}
      <h2>{name}</h2>
      <textarea class="input" id="project-{k}" aria-label={name} placeholder={hint} spellcheck="false" bind:value={text[k]} oninput={() => typed(k)} onblur={() => save(k)}></textarea>
    {/each}
  {:else if page.project}<div class="dv-none">{page.project.folder ? "This folder cannot be opened from here. For a folder inside WSL, link it as \\\\wsl.localhost\\…" : "Link this space to a code folder first."}</div>{/if}
</main>
<style>
  textarea { width: 100%; min-height: 150px; resize: vertical; font-family: var(--mono, monospace); line-height: 1.5; }
</style>
