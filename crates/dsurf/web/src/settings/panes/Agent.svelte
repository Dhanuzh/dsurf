<script lang="ts">
  import Toggle from "../ui/Toggle.svelte";
  import Row from "../ui/Row.svelte";
  import Seg from "../ui/Seg.svelte";
  import Select from "../ui/Select.svelte";
  import { app, toast } from "../state.svelte";
  import { api, apiRefresh, setPref } from "../../lib/bridge";
  import { onMount } from "svelte";

  onMount(() => api("agent_log"));
  const a = $derived(app.D.agent);
  const off = $derived(!!app.D.prefs.ai_off);
  const prov = $derived((a.providers || []).find((p: { id: string }) => p.id === a.provider) || { id: "anthropic", name: "Anthropic (Claude)", needs_key: true });
  const builtIn = $derived(a.backend !== "dcode");
  const known = $derived((a.claude_models || []).map(([id]: [string]) => id));
  let other = $state(false); // "Other model…" picked: show the free-text box
  const showModel = $derived(prov.id !== "anthropic" || other || !known.includes(a.model));
  const KEY_HINT: Record<string, string> = { anthropic: "sk-ant-…", openai: "sk-…", openrouter: "sk-or-…", gemini: "AIza…" };
  let key = $state("");
  function setNote(text: string, cls = "muted") { app.agentNote = { text, cls }; }

  // Facts the agent keeps for every run ("remember that …" adds one).
  let memory = $state("");
  let memoryFor: unknown = null;
  $effect(() => {
    const facts = app.D.prefs.agent_memory;
    if (facts !== memoryFor) { memoryFor = facts; memory = (facts || []).join("\n"); }
  });

  // Where agents may act.
  const RULES: [string, string][] = [["allow", "Allow"], ["ask", "Always ask"], ["block", "Block"]];
  const sites = $derived((app.D.prefs.agent_sites || []) as { host: string; rule: string }[]);
  let host = $state("");
  let rule = $state("block");
  function addRule() {
    const h = host.trim();
    if (!h) return;
    setPref({ agent_sites: [...sites.filter((x) => x.host !== h), { host: h, rule }] });
    host = "";
  }
  const ruleDesc = (r: string) => r === "block" ? "Agents cannot open or act here." : r === "ask" ? "Every agent action here needs your OK." : "Trusted: no new-site question (risky actions still ask).";
  function when(at: number) {
    const d = new Date(at * 1000);
    return d.toDateString() === new Date().toDateString()
      ? d.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" })
      : d.toLocaleDateString(undefined, { month: "short", day: "numeric" });
  }
</script>

<datalist id="agent-models">
  {#each app.agentModels as m (m)}<option value={m}></option>{/each}
  {#if prov.id === "anthropic"}{#each known as id (id)}<option value={id}></option>{/each}{/if}
</datalist>

<div class="group">
  <Row title="AI features" desc={off ? "Everything that uses AI is hidden and nothing of it runs. Connected tools such as dcode-ai cannot reach dsurf." : "Off hides the agent, Work, Ask, Summarize and Translate everywhere, stops what runs, and refuses connected tools such as dcode-ai."} k="ai agent off on disable hide turn">
    <input class="switch" type="checkbox" aria-label="AI features" checked={!off} onchange={(e) => setPref({ ai_off: !e.currentTarget.checked })} />
  </Row>
</div>
{#if !off}
<p class="lead">The agent panel (Ctrl+Shift+E) and the Agent Center read and act on pages for you. Every risky step asks first; logins are filled without the model seeing passwords. dsurf works fully with no model set up.</p>
<div class="group">
  <Seg key={(v) => apiRefresh("agent_backend", { text: v })} title="Engine" desc="dsurf's built-in agent with a model you choose, or dcode-ai (uses dcode-ai's own sign-in and models)."
    options={[["claude", "Built-in agent"], ["dcode", "dcode-ai"]]} value={a.backend} />
  {#if builtIn}
    <Toggle key="local_first" title="Use a model on this computer when one runs" desc="Questions about a page go to Ollama or LM Studio if it is started: free, and the page stays here. Tasks that act on pages keep your chosen model." />
    <Row title="Provider" desc={prov.local ? "Runs on this computer: page content stays here." : "Page content you ask about is sent to this provider."}>
      <select class="input" aria-label="Provider" onchange={(e) => apiRefresh("agent_provider", { text: e.currentTarget.value })}>
        {#each a.providers || [] as p (p.id)}<option value={p.id} selected={p.id === prov.id}>{p.name}</option>{/each}
      </select>
    </Row>
    {#if prov.needs_key || prov.id === "custom"}
      <Row title={`${prov.name.replace(/ \(.*\)$/, "")} API key`} desc={a.has_key ? "Saved in the system keychain." : prov.needs_key ? "Not set." : "Only if your server needs one."}>
        <input aria-label="API key" class="input" type="password" autocomplete="off" style="width: 240px" bind:value={key}
          placeholder={a.has_key ? "Key saved — paste to replace" : KEY_HINT[prov.id] || "API key (optional)"} />
        <button class="btn primary" onclick={() => { if (key.trim()) { apiRefresh("agent_set_key", { text: key.trim() }); key = ""; } }}>Save key</button>
      </Row>
    {/if}
    {#if prov.id !== "anthropic"}
      <Row title="Endpoint" desc={prov.local ? "Start the server first (Ollama: “ollama serve”; LM Studio: Developer › Start server)." : "OpenAI-compatible base URL."}>
        <input class="input" style="width: 300px" aria-label="Endpoint" value={a.base_url || ""} onchange={(e) => apiRefresh("agent_base_url", { text: e.currentTarget.value.trim() })} />
      </Row>
    {/if}
    <Row title="Model" desc="Used for Ask and Agent. Opus 5.5 is the best default; a cheaper one helps with simple tasks.">
      {#if prov.id === "anthropic"}
        <select class="input" aria-label="Claude model" onchange={(e) => { const v = e.currentTarget.value; if (v) { other = false; apiRefresh("agent_model", { text: v }); } else other = true; }}>
          {#each a.claude_models || [] as [id, label] (id)}<option value={id} selected={id === a.model && !other}>{label}</option>{/each}
          <option value="" selected={other || !known.includes(a.model)}>Other model…</option>
        </select>
      {/if}
      {#if showModel}
        <input class="input" style="width: 260px" list="agent-models" aria-label="Model" value={a.model} onchange={(e) => apiRefresh("agent_model", { text: e.currentTarget.value.trim() })} />
      {/if}
      {#if prov.id !== "anthropic"}
        <button class="btn" onclick={() => { setNote("Asking the provider…"); api("agent_models_fetch"); }}>Load models</button>
      {/if}
    </Row>
    {#if prov.id === "anthropic" && /^claude-opus-5-5/.test(a.model)}
      <Row title="Fast mode" desc="Answers up to 2.5x faster; costs twice as much.">
        <input type="checkbox" aria-label="Fast mode" checked={!!a.fast} onchange={(e) => apiRefresh("agent_fast", { text: e.currentTarget.checked ? "on" : "" })} />
      </Row>
    {/if}
    <Row title="Budget per run" desc="Stop a task once it has cost this much, in US dollars (Claude models).">
      <input class="input" style="width: 100px" placeholder="No limit" aria-label="Budget per run in dollars" value={a.budget || ""} onchange={(e) => apiRefresh("agent_budget", { text: e.currentTarget.value.trim() })} />
    </Row>
    <Row title="Check">
      <button class="btn" onclick={() => { setNote("Testing…"); api("agent_test"); }}>Test connection</button>
      <span class={app.agentNote.cls}>{app.agentNote.text}</span>
    </Row>
  {:else}
    <Row title="Model" desc="Chosen inside dcode-ai."><span class="chip">dcode-ai</span></Row>
  {/if}
  {#if a.backend === "dcode"}
    <Row title="dcode-ai command" desc={'Set "dcode_command" in agent.json to change it.'}><span class="chip">{a.dcode_command || "dcode-ai acp"}</span></Row>
  {/if}
</div>

{#if builtIn}
  <h2>Model per agent type</h2>
  <p class="muted">Agent Center tasks can use a different model by type, for example a cheaper one for extraction.</p>
  <div class="group">
    {#each [["research", "Research and Work canvas"], ["extract", "Extract"], ["compare", "Compare"], ["write", "Writing"], ["browse", "Browser tasks"]] as [id, name] (id)}
      <Row title={name}>
        <input class="input" style="width: 220px" placeholder="Same as default" list="agent-models" aria-label={`${name} model`}
          value={(a.agent_models || {})[id] || ""} onchange={(e) => apiRefresh("agent_type_model", { type: id, text: e.currentTarget.value.trim() })} />
      </Row>
    {/each}
  </div>
{/if}

<h2>What the agent remembers</h2>
<div class="group">
  <textarea aria-label="What the agent remembers" class="input" rows="5" style="width: 100%" placeholder="One fact per line, e.g. I live in Bengaluru · Show prices in INR" bind:value={memory}></textarea>
  <Row title="Facts" desc="The agent and Work use these when they matter. Tell the agent “remember that …” to add one.">
    <button class="btn small" onclick={() => { apiRefresh("memory_set", { facts: memory.split("\n").map((x) => x.trim()).filter(Boolean) }); toast("Saved"); }}>Save</button>
  </Row>
</div>

<h2>Where agents browse</h2>
<div class="group">
  <Select key="agent_profile" title="Where agents browse" desc="Background tasks, Work helpers and connected tools such as dcode-ai work in their own window. With a separate profile they have their own logins; with one of yours they are signed in wherever you are." options={[
    ["agent", "Separate agent window, own logins (safest)"],
    ["window", "My window: agent tabs open next to mine"],
    ["default", "Separate window with my logins"],
    ...app.D.prefs.profiles.map((p: { id: string; name: string }) => [p.id, `${p.name} profile (shares its logins)`] as [string, string]),
  ]} />
  {#if app.D.prefs.agent_profile !== "agent"}
    <div class="row warn-row">Agents can now act on sites where you are signed in: read your mail, post, buy. Risky actions still ask you first, and dcode-ai must be allowed at the doorbell. To let an agent use only the tab in front of you instead, use “/browser dsurf tab” in dcode-ai.</div>
  {/if}
</div>

<h2>Site rules</h2>
<div class="group">
  <Row title="Add a rule" desc="Applies to dsurf's agent and to connected tools such as dcode-ai. A rule for example.com covers its subdomains." k="agent site rule block allow ask">
    <input class="input" style="width: 200px" placeholder="example.com" aria-label="Site" bind:value={host} onkeydown={(e) => e.key === "Enter" && addRule()} />
    <select aria-label="Rule for the new site" class="input" bind:value={rule}>{#each RULES as [v, l] (v)}<option value={v}>{l}</option>{/each}</select>
    <button class="btn primary" onclick={addRule}>Add</button>
  </Row>
  {#each sites as r, i (r.host)}
    <Row title={r.host} desc={ruleDesc(r.rule)} k="agent site rule">
      <select aria-label={"Rule for " + r.host} class="input" onchange={(e) => { const n = sites.slice(); n[i] = { host: r.host, rule: e.currentTarget.value }; setPref({ agent_sites: n }); }}>
        {#each RULES as [v, l] (v)}<option value={v} selected={v === r.rule}>{l}</option>{/each}
      </select>
      <button class="btn" onclick={() => setPref({ agent_sites: sites.filter((_, j) => j !== i) })}>Remove</button>
    </Row>
  {/each}
</div>

<h2>Activity</h2>
<div class="group agent-log">
  {#if !app.agentLog}
    <div class="row muted">Loading…</div>
  {:else}
    <Row title="What agents did" desc={app.agentLog.length ? `Last ${app.agentLog.length} actions, newest first. Typed text is not kept.` : "Nothing yet."} k="agent activity log history">
      {#if app.agentLog.length}<button class="btn" onclick={() => api("agent_log_clear")}>Clear</button>{/if}
    </Row>
    {#each app.agentLog.slice(0, 80) as e, i (i)}
      <div class="row log-row {e.result === 'done' ? 'ok' : 'bad'}">
        <span class="when">{when(e.at)}</span><span class="who">{e.who}</span><span class="site">{e.site || "—"}</span>
        <span class="what">{e.what}</span><span class="res">{e.result}</span>
      </div>
    {/each}
  {/if}
</div>
{/if}
