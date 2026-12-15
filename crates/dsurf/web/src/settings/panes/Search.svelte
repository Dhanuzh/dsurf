<script lang="ts">
  import Toggle from "../ui/Toggle.svelte";
  import TextPref from "../ui/TextPref.svelte";
  import { app, toast } from "../state.svelte";
  import { setPref } from "../../lib/bridge";
  import { words } from "../../lib/actions";

  const P = $derived(app.D.prefs);
  const origin = (t: string) => new URL(t.replace("{q}", "x")).origin;
</script>

<h2>Default search engine</h2>
<div class="group">
  <div class="row stack" use:words={["search engine default google duckduckgo bing brave kagi", app.query]}>
    <div class="engines">
      {#each app.D.search_engines as e (e.id)}
        <button class="engine" aria-pressed={P.search_engine === e.id} onclick={() => setPref({ search_engine: e.id })}>
          <img src={origin(e.template) + "/favicon.ico"} alt="" onerror={(ev) => (ev.currentTarget as HTMLElement).remove()} />
          <span>{e.name}</span>
        </button>
      {/each}
      <button class="engine" aria-pressed={P.search_engine === "custom"} onclick={() => {
        if (!P.custom_search.includes("{q}")) { toast("Enter a search URL with {q} first"); return; }
        setPref({ search_engine: "custom" });
      }}><span>Custom…</span></button>
    </div>
  </div>
  <TextPref key="custom_search" title="Custom search URL" desc="Use {'{q}'} where the search words go." placeholder="https://example.com/search?q={'{q}'}" />
</div>
<h2>Suggestions</h2>
<div class="group">
  <Toggle key="search_suggestions" title="Suggest pages from history while typing" />
</div>
