<script lang="ts">
  // dsurf Work: describe an outcome; helpers browse in parallel and every
  // step, page and result is laid out on a pannable, zoomable canvas.
  import { onMount, tick, untrack } from "svelte";
  import Icon from "../lib/Icon.svelte";
  import { api } from "../lib/bridge";
  import Card from "./Card.svelte";
  import Skills from "./Skills.svelte";
  import { BUSY, COL, STATUS, WIDTH, cards, wk, type Json } from "./state.svelte";

  let canvas: HTMLDivElement;
  let goalEl: HTMLTextAreaElement;
  let paths = $state<{ d: string; live: boolean }[]>([]);
  let smooth = $state(false);
  let panning = $state(false);
  let skill = $state("");
  let editing = $state(false);
  let armed = $state(false);
  let shownWork: number | null = null;

  const D = $derived(wk.D);
  const work = $derived(D ? D.work : null);
  const view = wk.view;

  function when(secs: number) {
    const d = new Date(secs * 1000), now = new Date();
    return d.toDateString() === now.toDateString()
      ? d.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" })
      : d.toLocaleDateString(undefined, { month: "short", day: "numeric" });
  }

  // Columns; helpers stacked, each helper's pages beside it, answer and
  // next steps on the right. Cards placed by hand keep their place.
  function layout(w: Json) {
    const gap = 22;
    const h = (id: string) => (cards.get(id) ? cards.get(id)!.offsetHeight : 100);
    const pos: Record<string, [number, number]> = {};
    let y = 0;
    for (const hp of w.nodes.filter((n: Json) => n.kind === "helper")) {
      const srcs = w.nodes.filter((n: Json) => n.kind === "source" && n.parent === hp.id);
      const srcH = srcs.reduce((a: number, s: Json) => a + h(s.id) + 12, -12);
      const block = Math.max(h(hp.id), srcH);
      pos[hp.id] = [COL.helper, y];
      let sy = y;
      for (const s of srcs) { pos[s.id] = [COL.source, sy]; sy += h(s.id) + 12; }
      y += block + gap * 2;
    }
    const total = Math.max(y - gap * 2, h("goal"));
    pos.goal = [COL.goal, Math.max(0, total / 2 - h("goal") / 2)];
    const ansX = w.nodes.some((n: Json) => n.kind === "source") ? COL.answer : COL.source;
    pos.answer = [ansX, 0];
    pos.tasks = [ansX + WIDTH.answer + 60, 0];
    const out: Record<string, [number, number]> = {};
    for (const n of w.nodes) out[n.id] = wk.moved[n.id] || n.pos || pos[n.id] || [0, 0];
    wk.pos = out;
    // Edges from each parent's right side to the child's left side.
    const byId = Object.fromEntries(w.nodes.map((n: Json) => [n.id, n]));
    const ps: { d: string; live: boolean }[] = [];
    for (const n of w.nodes) {
      for (const pid of String(n.parent || "").split(",").filter(Boolean)) {
        const p = byId[pid];
        const a = cards.get(pid), b = cards.get(n.id);
        if (!p || !a || !b) continue;
        const pp = out[pid], np = out[n.id];
        const x1 = pp[0] + a.offsetWidth, y1 = pp[1] + Math.min(28, a.offsetHeight / 2);
        const x2 = np[0], y2 = np[1] + Math.min(28, b.offsetHeight / 2);
        const dx = Math.max(40, (x2 - x1) / 2);
        ps.push({ d: `M${x1},${y1} C${x1 + dx},${y1} ${x2 - dx},${y2} ${x2},${y2}`, live: (n.kind === "helper" && n.status === "running") || (n.kind === "source" && p.status === "running") });
      }
    }
    paths = ps;
  }

  function zoomAt(k: number, cx: number, cy: number) {
    k = Math.min(2, Math.max(0.25, k));
    view.x = cx - (cx - view.x) * (k / view.k);
    view.y = cy - (cy - view.y) * (k / view.k);
    view.k = k;
  }
  function fit(user = true) {
    const w = wk.D && wk.D.work;
    if (!w) return;
    let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
    for (const n of w.nodes) {
      const c = cards.get(n.id);
      const p = wk.pos[n.id];
      if (!c || !p) continue;
      x0 = Math.min(x0, p[0]); y0 = Math.min(y0, p[1]);
      x1 = Math.max(x1, p[0] + c.offsetWidth); y1 = Math.max(y1, p[1] + c.offsetHeight);
    }
    if (w.status === "planning" || w.status === "writing") x1 = Math.max(x1, COL.answer + 300);
    if (!isFinite(x0)) return;
    const r = canvas.getBoundingClientRect();
    const pad = 60;
    const k = Math.min(1.1, Math.max(0.6, Math.min((r.width - pad * 2) / (x1 - x0), (r.height - pad * 2 - 90) / (y1 - y0))));
    view.k = k;
    view.x = Math.max(pad, (r.width - (x1 - x0) * k) / 2) - x0 * k;
    view.y = Math.max(pad, (r.height - 90 - (y1 - y0) * k) / 2) - y0 * k;
    if (user) view.user = false;
    smooth = true;
    setTimeout(() => (smooth = false), 300);
  }

  // Lay out again after each change is drawn (cards are measured).
  $effect(() => {
    const w = work;
    void JSON.stringify(wk.moved);
    void JSON.stringify(wk.open);
    untrack(() => {
      if (!w) { shownWork = null; paths = []; return; }
      if (shownWork !== w.id) { shownWork = w.id; view.user = false; wk.moved = {}; }
    });
    tick().then(() => untrack(() => {
      if (!w || wk.D.work !== w) return;
      layout(w);
      if (!view.user) tick().then(() => fit(false));
    }));
  });

  let pan: { x: number; y: number } | null = null;
  function wheel(e: WheelEvent) {
    e.preventDefault();
    const r = canvas.getBoundingClientRect();
    view.user = true;
    if (e.ctrlKey || e.metaKey) zoomAt(view.k * Math.exp(-e.deltaY * 0.0022), e.clientX - r.left, e.clientY - r.top);
    else { view.x -= e.deltaX; view.y -= e.deltaY; }
  }
  onMount(() => {
    canvas.addEventListener("wheel", wheel, { passive: false });
    const resized = () => { if (wk.D && wk.D.work && !view.user) fit(false); };
    addEventListener("resize", resized);
    return () => { canvas.removeEventListener("wheel", wheel); removeEventListener("resize", resized); };
  });
  const zoomBy = (f: number) => { view.user = true; const r = canvas.getBoundingClientRect(); zoomAt(view.k * f, r.width / 2, r.height / 2); };

  const EXAMPLES = [
    ["compass", "Plan a 3-day trip to Lisbon in May: where to stay, what to see, rough budget"],
    ["scales", "Compare three uptime monitors for a small team: features, pricing, self-hosting"],
    ["chart-bar", "Research the best note-taking apps for students and pick one"],
    ["lightbulb", "Find five ideas for a weekend side project with Rust and summarize each"],
  ];
  function autosize() { goalEl.style.height = "auto"; goalEl.style.height = Math.min(160, goalEl.scrollHeight) + "px"; }
  function submit(e: SubmitEvent) {
    e.preventDefault();
    const t = wk.goal.trim();
    if (!t) return;
    api("work_start", { text: t, skill });
    wk.goal = "";
    tick().then(autosize);
  }
  // The picked method stays while it still exists.
  $effect(() => {
    const names = ((D && D.skills) || []).map((s: Json) => s.name);
    if (skill && !names.includes(untrack(() => skill))) skill = "";
  });
  let delTimer = 0;
</script>

<svelte:document onkeydown={(e) => { if (e.key === "Escape" && document.activeElement !== goalEl) dsurfClosePage(api, true); }} />

<div class="grain"></div>
<aside id="rail">
  <div class="rail-head"><span class="logo"><Icon name="tree-structure" /></span><span class="title">Work</span></div>
  <button class="btn primary new" id="new" onclick={() => { api("work_select", { work: 0 }); setTimeout(() => goalEl.focus(), 50); }}><Icon name="plus" cls="sm" />New work</button>
  <div id="list">
    {#if D}
      {#each D.works as w (w.id)}
        <button class="wk" class:on={work && w.id === work.id} onclick={() => api("work_select", { work: w.id })}><span class="dot {w.status}"></span><span class="wt"><span class="n">{w.title}</span><span class="d">{STATUS[w.status] || w.status} · {when(w.created)}</span></span></button>
      {/each}
      {#if !D.works.length}<div class="rail-empty">Your works appear here.</div>{/if}
    {/if}
  </div>
</aside>
<main id="main">
  <header id="bar">
    <span id="w-title" class="w-title">{work ? work.title : "Work"}</span>
    <span id="w-status" class="chip {work ? work.status : ''}" hidden={!work}>{work ? STATUS[work.status] || work.status : ""}</span>
    <span class="grow"></span>
    <button class="btn ghost" id="stop" hidden={!(work && BUSY.includes(work.status))} onclick={() => work && api("work_stop", { work: work.id })}><Icon name="stop" cls="sm" />Stop</button>
    <button class="icon-btn" id="del" class:armed title={armed ? "Click again to delete" : "Delete this work"} hidden={!work || BUSY.includes(work.status)}
      onclick={() => { if (armed) { api("work_delete", { work: work.id }); armed = false; } else { armed = true; clearTimeout(delTimer); delTimer = window.setTimeout(() => (armed = false), 3000); } }}><Icon name="trash" /></button>
    <button class="icon-btn" id="close" title="Close (Esc)" aria-label="Close" onclick={() => dsurfClosePage(api)}><Icon name="x" /></button>
  </header>
  <div id="canvas" class:panning bind:this={canvas} role="presentation"
    onpointerdown={(e) => { if ((e.target as Element).closest(".card")) return; pan = { x: e.clientX - view.x, y: e.clientY - view.y }; canvas.setPointerCapture(e.pointerId); panning = true; }}
    onpointermove={(e) => { if (!pan) return; view.x = e.clientX - pan.x; view.y = e.clientY - pan.y; view.user = true; }}
    onpointerup={() => { pan = null; panning = false; }} onpointercancel={() => { pan = null; panning = false; }}>
    <div id="world" class:smooth style:transform="translate({view.x}px, {view.y}px) scale({view.k})">
      <svg id="edges">{#each paths as p, i (i)}<path class={p.live ? "live" : ""} d={p.d} />{/each}</svg>
      <div id="nodes">
        {#if work}
          {#key work.id}
            {#each work.nodes as n (n.id)}<Card {n} {work} />{/each}
            {#if work.status === "planning"}<div class="card planning" style:transform="translate({COL.helper}px, 0px)"><span class="spin"></span><span>Planning the work…</span></div>{/if}
            {#if work.status === "writing"}<div class="card writing" style:transform="translate({COL.answer}px, 0px)"><span class="spin"></span><span>Writing up the result…</span></div>{/if}
          {/key}
        {/if}
      </div>
    </div>
  </div>
  <div id="zoom" hidden={!work}>
    <button class="icon-btn" id="z-out" title="Zoom out" aria-label="Zoom out" onclick={() => zoomBy(1 / 1.2)}><Icon name="magnifying-glass-minus" /></button>
    <span id="z-val">{Math.round(view.k * 100)}%</span>
    <button class="icon-btn" id="z-in" title="Zoom in" aria-label="Zoom in" onclick={() => zoomBy(1.2)}><Icon name="magnifying-glass-plus" /></button>
    <button class="icon-btn" id="z-fit" title="Fit to view" aria-label="Fit to view" onclick={() => fit(true)}><Icon name="frame-corners" /></button>
  </div>
  <div id="empty" hidden={!!work}>
    <div class="hero">
      <span class="hero-ic"><Icon name="tree-structure" cls="xl" /></span>
      <h1>Describe an outcome.</h1>
      <p>Plan a trip, compare vendors, research a topic. Helpers browse in parallel, every step shows up here, and the result stays on the canvas.</p>
      <div class="chips" id="examples">
        {#each EXAMPLES as [i, t] (t)}<button class="ex" onclick={() => { wk.goal = t; tick().then(() => { autosize(); goalEl.focus(); }); }}><Icon name={i} cls="sm" /><span>{t}</span></button>{/each}
      </div>
    </div>
  </div>
  <form id="composer" autocomplete="off" onsubmit={submit}>
    <Icon name="sparkle" cls="accent-ic" />
    <textarea aria-label="What should come out" id="goal" rows="1" placeholder="Describe an outcome… e.g. compare three uptime monitors for a small team" bind:this={goalEl} bind:value={wk.goal}
      oninput={autosize} onkeydown={(e) => { if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); (e.currentTarget.form as HTMLFormElement).requestSubmit(); } }}></textarea>
    <select id="skill" class="skill-pick" title="Method: a saved skill shapes the plan and the write-up" aria-label="Skill" value={skill}
      onchange={(e) => { const v = e.currentTarget.value; if (v === "__edit") { e.currentTarget.value = skill; editing = true; } else skill = v; }}>
      <option value="">No method</option>
      {#each (D && D.skills) || [] as s (s.name)}<option value={s.name}>{s.name}</option>{/each}
      <option value="__edit">Edit skills…</option>
    </select>
    <button class="btn primary" id="go" type="submit"><Icon name="paper-plane-right" cls="sm" />Start</button>
  </form>
  {#if editing}<Skills skills={(D && D.skills) || []} onclose={() => (editing = false)} />{/if}
  <div id="note" class="model-note" hidden={!D || !!D.model}>{D && D.dcode
    ? "With dcode-ai as the engine, Work runs one helper and keeps its answer. Choose Claude API in the agent panel (Ctrl+Shift+E) for parallel helpers and a written-up result."
    : "Work needs a model: add an Anthropic API key, or pick dcode-ai, in the agent panel (Ctrl+Shift+E)."}</div>
</main>
<div id="toast" hidden={!wk.toast} role="status">{#if wk.toast}<Icon name="check-circle" cls="sm" /><span>{wk.toast}</span>{/if}</div>
