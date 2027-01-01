<script lang="ts">
  import Row from "../ui/Row.svelte";
  import Toggle from "../ui/Toggle.svelte";
  import TextPref from "../ui/TextPref.svelte";
  import { app, toast } from "../state.svelte";
  import { setPref } from "../../lib/bridge";
  import { words } from "../../lib/actions";

  const P = $derived(app.D.prefs);
  const origin = (t: string) => new URL(t.replace("{q}", "x")).origin;

  // Your own Tab searches.
  type Site = { name: string; key: string; url: string };
  const own = $derived((P.site_searches || []) as Site[]);
  let key = $state(""), url = $state("");
  function put(list: Site[]) { setPref({ site_searches: list }); }
  function change(i: number, part: Partial<Site>) {
    const n = own.slice();
    n[i] = { ...n[i], ...part };
    if (!usable(n[i], i)) { put(own.slice()); return; }
    put(n);
  }
  function usable(s: Site, at = -1): boolean {
    const k = s.key.trim().toLowerCase();
    if (!k || /\s/.test(k)) { toast("Use one short word to type"); return false; }
    if (own.some((o, i) => i !== at && o.key === k)) { toast(`“${k}” is already used`); return false; }
    if (!/^https?:\/\/\S+$/i.test(s.url.trim()) || !s.url.includes("{q}")) { toast("Enter a web address with {q} where the words go"); return false; }
    return true;
  }
  function add() {
    const s = { key: key.trim().toLowerCase(), url: url.trim(), name: "" };
    if (!usable(s)) return;
    try { s.name = new URL(s.url.replace("{q}", "x")).hostname.replace(/^www\./, ""); } catch { s.name = s.key; }
    put([...own, s]);
    key = url = "";
  }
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
<h2>Search a site with Tab</h2>
<p class="lead">Type a short word in the command bar, press Tab, then what you look for. YouTube (yt), GitHub (gh), Wikipedia (wiki) and 20 others are ready. Add your own here, or search on a site and run “Add Tab search for this site” from the command bar (Ctrl+K).</p>
<div class="group">
  {#each own as s, i (s.key)}
    <Row title={s.name} desc={`Type “${s.key}”, then Tab`} k="tab site search keyword own">
      <input class="input" style="width: 84px" aria-label={`Word for ${s.name}`} value={s.key} spellcheck="false" onchange={(e) => change(i, { key: e.currentTarget.value.trim().toLowerCase() })} />
      <input class="input" style="width: 250px" aria-label={`Address for ${s.name}`} value={s.url} spellcheck="false" onchange={(e) => change(i, { url: e.currentTarget.value.trim() })} />
      <button class="btn" onclick={() => put(own.filter((_, j) => j !== i))}>Remove</button>
    </Row>
  {/each}
  <Row title="Add a site" desc="Use {'{q}'} where the words go." k="tab site search keyword own">
    <input class="input" style="width: 84px" placeholder="jira" aria-label="Word to type" bind:value={key} spellcheck="false" onkeydown={(e) => e.key === "Enter" && add()} />
    <input class="input" style="width: 250px" placeholder="https://example.com/search?q={'{q}'}" aria-label="Search address" bind:value={url} spellcheck="false" onkeydown={(e) => e.key === "Enter" && add()} />
    <button class="btn primary" onclick={add}>Add</button>
  </Row>
</div>
