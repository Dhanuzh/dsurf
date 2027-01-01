<script lang="ts">
  // dsurf first-run tour: import, search engine, Essentials, Shields, agent,
  // colours, glass/gestures/calendar, then shortcuts.
  import Icon from "../lib/Icon.svelte";
  import Nav from "./Nav.svelte";
  import { api } from "../lib/bridge";
  import { APPS, BROWSER_ICON, COLORS, STEP_COUNT, faviconOf, templateHost } from "./steps";
  import { preview, wel } from "./state.svelte";

  const c = wel.choice;
  const imp = wel.imp;
  const next = () => (wel.step = Math.min(STEP_COUNT - 1, wel.step + 1));
  const back = () => (wel.step = Math.max(0, wel.step - 1));
  function finish(skip: boolean) {
    if (skip) { api("welcome_dismiss"); api("dock_close"); return; }
    const data = wel.data;
    api("welcome_finish", { search: c.search, shields: data && data.shields ? c.shields : "", essentials: [...c.essentials], color: c.color || "" });
    const patch: Record<string, boolean | string> = { gestures: c.gestures, level: c.level };
    if (data && data.glass_supported) patch.glass = c.glass;
    api("pref_set", { patch });
    if (/^(https?|webcals?):\/\//i.test(c.calendar)) api("calendar_add", { url: c.calendar });
  }
  // Pictures that fail stay invisible (keeps the layout).
  const hide = (e: Event) => ((e.currentTarget as HTMLElement).style.visibility = "hidden");
  $effect(() => {
    if (wel.step === 1 && !imp.sources && !imp.scanning) { imp.scanning = true; api("import_scan"); }
  });
  let key = $state("");
  const errs = $derived(Object.values(imp.done).flatMap((r) => r.errors || []));
</script>

<svelte:document onkeydown={(e) => { if (e.key === "Escape") finish(true); }} />

{#snippet cic(name: string)}<span class="cic"><Icon {name} cls="lg" /></span>{/snippet}
{#snippet option(pressed: boolean, icon: string, name: string, sub: string, onclick: () => void)}
  <button class="choice" aria-pressed={pressed} {onclick}>{@render cic(icon)}<span><span>{name}</span><span class="sub">{sub}</span></span></button>
{/snippet}

<div class="grain"></div>
<div class="welcome">
  {#if wel.data}
    {#key wel.step}
      <div class="wcard" id="card">
        {#if wel.step === 0}
          <h1>Welcome to <span class="accent">dsurf</span><br />a calmer way to browse.</h1>
          <p class="lead">Spaces for each part of your life, a sidebar that stays out of the way, ads blocked, and an agent when you want one. Let's set it up in under a minute.</p>
          <div class="choices">
            {#each [["simple", "Simple", "Tabs, bookmarks and nothing in the way.", "globe-simple"], ["work", "Work", "Calendar, tasks, notes and an agent when you ask.", "briefcase"], ["dev", "Developer", "Also local sites, their errors, and dcode-ai.", "code"]] as [id, name, sub, icon] (id)}
              {@render option(c.level === id, icon, name, sub, () => { c.level = id; c.ai = id === "simple" ? "off" : id === "dev" ? "dcode" : "later"; })}
            {/each}
          </div>
          <Nav left={["Skip for now", () => finish(true)]} right={["Let's go", next]} />
        {:else if wel.step === 1}
          <h1>Bring your stuff.</h1>
          <p class="lead">Import bookmarks, history and pinned sites from the browser you used before. Passwords and cookies are never read.</p>
          <div class="choices">
            {#each imp.sources || [] as src (src.id)}
              {@const r = imp.done[src.id]}
              <button class="choice" aria-pressed={!!r} disabled={!!imp.running}
                onclick={() => { imp.running = src.id; const p = src.profiles[0]; api("import_run", { browser: src.id, profile: p ? p.id : "", bookmarks: true, history: true, essentials: true, spaces: true }); }}
              >{@render cic(BROWSER_ICON[src.id] || "browser")}<span><span>{src.name}</span><span class="sub">{r ? `${r.bookmarks} bookmarks · ${r.history} pages` : imp.running === src.id ? "Importing…" : src.id === "arc" ? "Spaces, folders, pinned tabs, favorites, history" : "Bookmarks, history, pinned sites"}</span></span></button>
            {/each}
          </div>
          {#if errs.length && !imp.running}
            <div class="import-status"><Icon name="warning" cls="sm" />{errs[0]}</div>
          {:else}
            <div class="import-status" class:busy={!imp.sources || !!imp.running}>{!imp.sources ? "Looking for other browsers…" : !imp.sources.length ? "No other browsers found. You can import later from Settings › Import Data." : imp.running ? "Importing… (if it says the browser is busy, close it and try again)" : ""}</div>
          {/if}
          <Nav left={["Back", back]} right={[Object.keys(imp.done).length ? "Continue" : "Skip", next]} />
        {:else if wel.step === 2}
          <h1>Pick your search engine.</h1>
          <p class="lead">Used when you type words instead of an address. Change it any time in Settings.</p>
          <div class="choices">
            {#each wel.data.engines as e (e.id)}
              <button class="choice" aria-pressed={c.search === e.id} onclick={() => (c.search = e.id)}><img alt="" src={faviconOf(templateHost(e.id))} onerror={hide} /><span>{e.name}</span></button>
            {/each}
          </div>
          <Nav left={["Back", back]} right={["Continue", next]} />
        {:else if wel.step === 3}
          <h1>Choose your Essentials.</h1>
          <p class="lead">Apps you use every day sit at the top of the sidebar in every space, one click away.</p>
          <div class="apps">
            {#each APPS as [name, url] (url)}
              <button class="app" aria-pressed={c.essentials.includes(url)}
                onclick={() => (c.essentials = c.essentials.includes(url) ? c.essentials.filter((x) => x !== url) : [...c.essentials, url])}><img alt="" src={faviconOf(url)} onerror={hide} /><span>{name}</span></button>
            {/each}
          </div>
          <Nav left={["Back", back]} right={[c.essentials.length ? `Add ${c.essentials.length}` : "Skip", next]} />
        {:else if wel.step === 4}
          <h1>Block ads and trackers?</h1>
          <p class="lead">dsurf's Shields work like Brave's. You can change them per site from the shield button.</p>
          <div class="choices">
            {#each [["standard", "Block ads and trackers", "Recommended. Pages load faster and lighter.", "shield-check"], ["aggressive", "Block more", "Also first-party trackers; a few sites may break.", "shield"], ["off", "Show everything", "No blocking.", "shield-slash"]] as [id, name, sub, icon] (id)}
              {@render option(c.shields === id, icon, name, sub, () => (c.shields = id))}
            {/each}
          </div>
          <Nav left={["Back", back]} right={["Continue", next]} />
        {:else if wel.step === 5}
          <!-- The agent is optional: dsurf works fully without a model. -->
          <h1>Want an agent?</h1>
          <p class="lead">It summarizes pages, compares, fills forms and runs tasks in the background. Risky steps always ask you first; passwords are never typed by it.</p>
          <div class="choices">
            {#each [["later", "Not now", "Set it up any time in Settings › AI Agent.", "timer"], ["key", "I have an Anthropic key", "Claude reads and acts on pages with your key.", "key"], ["dcode", "Use dcode-ai", "Runs on your Claude plan, Copilot or a local model.", "terminal-window"], ["off", "No AI at all", "Hides everything that uses it. One switch in Settings › AI Agent brings it back.", "eye-slash"]] as [id, name, sub, icon] (id)}
              {@render option(c.ai === id, icon, name, sub, () => (c.ai = id))}
            {/each}
          </div>
          {#if c.ai === "key"}
            <form class="key-row" onsubmit={(e) => { e.preventDefault(); if (!key.trim()) return; api("agent_set_key", { text: key.trim() }); key = ""; c.aiSaved = true; }}>
              <input class="input" type="password" autocomplete="off" placeholder={c.aiSaved ? "Key saved" : "sk-ant-…"} aria-label="Anthropic API key" bind:value={key} />
              <button class="btn" type="submit">{c.aiSaved ? "Saved" : "Save key"}</button>
            </form>
            <p class="fine">Kept in the system keychain. OpenAI, OpenRouter, Gemini, Ollama and LM Studio are in Settings › AI Agent.</p>
          {/if}
          <Nav left={["Back", back]} right={["Continue", () => { if (c.ai === "dcode") api("agent_backend", { text: "dcode" }); api("pref_set", { patch: { ai_off: c.ai === "off" } }); next(); }]} />
        {:else if wel.step === 6}
          <h1>Your space, your colours.</h1>
          <p class="lead">Every space can have its own colour, gradient and texture (right-click a space → Theme…).</p>
          <div class="swatches">
            {#each COLORS as col (col)}<button style:background={col} aria-pressed={c.color === col} title={col} aria-label={col} onclick={() => { c.color = col; preview(col); }}></button>{/each}
          </div>
          <Nav left={["Back", back]} right={["Continue", next]} />
        {:else if wel.step === 7}
          <!-- Make it yours: glass, gestures and a calendar in the sidebar. -->
          <h1>Make it yours.</h1>
          <p class="lead">A few things you can switch now or any time in Settings.</p>
          <div class="choices">
            {#if wel.data.glass_supported}{@render option(c.glass, "drop", "Glass", "The desktop shows through the sidebar and pop-ups, blurred.", () => (c.glass = !c.glass))}{/if}
            {@render option(c.gestures, "cursor-click", "Mouse gestures", "Hold the right button and draw: ← back, → forward, ↑ new tab, ↓→ close tab.", () => (c.gestures = !c.gestures))}
          </div>
          <div class="cal-row">{@render cic("calendar-blank")}<input aria-label="Calendar link" class="input" placeholder="Calendar link (ICS), optional" spellcheck="false" value={c.calendar} oninput={(e) => (c.calendar = e.currentTarget.value.trim())} /></div>
          <p class="lead small-lead">Outlook: Settings › Calendar › Shared calendars › Publish, copy the ICS link. Google: calendar settings › Secret address in iCal format. Today's meetings then show in the sidebar.</p>
          <Nav left={["Back", back]} right={["Continue", next]} />
        {:else}
          <h1>All set.</h1>
          <p class="lead">{c.ai === "off" ? "Tasks" : "Agents, Tasks"}, Notes and the Library sit at the bottom of the sidebar:</p>
          <div class="tour-dock">
            {#each [["robot", "Agents", "Running, finished and scheduled agents"], ["check-square", "Tasks", "Lists, repeats and a week view"], ["notepad", "Notes", "Markdown files with folders and tags"], ["books", "Library", "History, bookmarks, downloads"]] .filter(([, n]) => c.ai !== "off" || n !== "Agents") as [ic, name, what] (name)}
              <div class="td">{@render cic(ic)}<b>{name}</b><span>{what}</span></div>
            {/each}
          </div>
          <p class="lead small-lead">{#if c.ai !== "off"}Tell the agent “remember that …” and it keeps it in mind. {/if}Drop links on the sidebar to open or save them.</p>
          <p class="lead small-lead">A few shortcuts worth knowing:</p>
          <div class="keys">
            {#each [["Ctrl+K", c.ai === "off" ? "Commands, tabs and search" : "Commands, tabs and search; Ctrl+Enter asks the agent"], ["Ctrl+L", "Address bar (Ctrl+T for a new tab)"], ["Ctrl+Shift+E", "Agent panel"], ["Alt+click", "Preview a link (Glance)"], ["Ctrl+click", "Pick several tabs (Shift+click: all between)"], ["Ctrl+Shift+S", "Split view"], ["Ctrl+S", "Compact mode"], ["Ctrl+D", "Bookmark a page"], ["Ctrl+Tab", "Hold Ctrl: cards of your tabs, most recent first"], ["Ctrl+Shift+]", "Picture in picture"], ["Right-drag", "Mouse gestures (← back, → forward)"], ["Ctrl+,", "Settings"]] .filter(([, w]) => c.ai !== "off" || w !== "Agent panel") as [k, what] (k)}<kbd>{k}</kbd><span>{what}</span>{/each}
          </div>
          <Nav left={["Back", back]} right={["Start browsing", () => finish(false)]} />
        {/if}
      </div>
    {/key}
  {:else}
    <div class="wcard" id="card"></div>
  {/if}
</div>
