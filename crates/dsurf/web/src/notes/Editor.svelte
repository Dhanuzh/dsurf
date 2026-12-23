<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import { api } from "../lib/bridge";
  import { discard, flush, frontTags, nt, openNew, persist, popMenu, queue, setFrontTags, splitFront, tagsOf, toast, type Ed } from "./state.svelte";

  const ed = $derived(nt.ed as Ed);
  let ta: HTMLTextAreaElement | undefined = $state();
  let tagInput: HTMLInputElement | undefined = $state();
  let newTag = $state("");
  const fav = $derived(!!(ed && nt.notes.find((n) => n.name === ed.old)?.favorite));
  const ft = $derived(ed ? frontTags(ed.text) : []);
  const tags = $derived(ed ? tagsOf(ed.text) : []);
  const words = $derived(ed ? splitFront(ed.text).body.split(/\s+/).filter(Boolean).length : 0);

  type Tool = [string, string, () => void, string?] | "|";
  const TOOLS: Tool[] = [
    ["H1", "Heading 1", () => linePrefix("# ")],
    ["H2", "Heading 2", () => linePrefix("## ")],
    ["H3", "Heading 3", () => linePrefix("### ")],
    "|",
    ["text-b", "Bold (Ctrl+B)", () => wrap("**", "**"), "B"],
    ["text-i", "Italic (Ctrl+I)", () => wrap("*", "*"), "I"],
    ["text-s", "Strikethrough", () => wrap("~~", "~~"), "S"],
    ["code", "Inline code", () => wrap("`", "`")],
    "|",
    ["list", "Bulleted list", () => linePrefix("- ")],
    ["numbered", "Numbered list", () => linePrefix("1. "), "1."],
    ["check-square", "Checklist", () => linePrefix("- [ ] ")],
    ["quote", "Quote", () => linePrefix("> "), "❝"],
    "|",
    ["terminal-window", "Code block", () => wrap("\n```\n", "\n```\n")],
    ["link-simple", "Link (Ctrl+K)", () => link()],
    ["squares-four", "Table", () => insert("\n| Column | Column |\n| --- | --- |\n|  |  |\n")],
    ["minus", "Divider", () => insert("\n---\n")],
  ];
  const changed = (t: HTMLTextAreaElement) => t.dispatchEvent(new Event("input", { bubbles: true }));
  type Edit = { text: string; from: number; to: number; selA?: number; selB?: number };
  function edit(fn: (v: string, a: number, b: number) => Edit) {
    const t = ta;
    if (!t) return;
    t.focus();
    const r = fn(t.value, t.selectionStart, t.selectionEnd);
    t.setRangeText(r.text, r.from, r.to, "end");
    if (r.selA !== undefined) t.setSelectionRange(r.selA, r.selB!);
    changed(t);
  }
  function wrap(pre: string, post: string) {
    edit((v, a, b) => {
      const sel = v.slice(a, b);
      if (sel.startsWith(pre) && sel.endsWith(post) && sel.length >= pre.length + post.length) return { text: sel.slice(pre.length, sel.length - post.length), from: a, to: b };
      return { text: pre + sel + post, from: a, to: b, selA: a + pre.length, selB: a + pre.length + sel.length };
    });
  }
  function insert(s: string) { edit((_v, a, b) => ({ text: s, from: a, to: b })); }
  function linePrefix(p: string) {
    edit((v, a, b) => {
      const start = v.lastIndexOf("\n", a - 1) + 1;
      const endI = v.indexOf("\n", b);
      const end = endI < 0 ? v.length : endI;
      const lines = v.slice(start, end).split("\n");
      const all = lines.every((l) => l.startsWith(p));
      const strip = (l: string) => l.replace(/^(#{1,6} |- \[[ xX]\] |- |\d+\. |> )/, "");
      const out = lines.map((l, i) => (all ? l.slice(p.length) : (p === "1. " ? `${i + 1}. ` : p) + strip(l))).join("\n");
      return { text: out, from: start, to: end, selA: start, selB: start + out.length };
    });
  }
  function link() {
    edit((v, a, b) => {
      const sel = v.slice(a, b) || "link";
      const url = /^https?:\/\//.test(sel) ? sel : "https://";
      const text = /^https?:\/\//.test(sel) ? "link" : sel;
      const s = `[${text}](${url})`;
      return { text: s, from: a, to: b, selA: a + text.length + 3, selB: a + s.length - 1 };
    });
  }
  // Enter continues a list; Tab indents list items.
  function onKey(e: KeyboardEvent) {
    const t = e.currentTarget as HTMLTextAreaElement;
    if ((e.ctrlKey || e.metaKey) && !e.shiftKey) {
      const k = e.key.toLowerCase();
      if (k === "b") { e.preventDefault(); wrap("**", "**"); return; }
      if (k === "i") { e.preventDefault(); wrap("*", "*"); return; }
      if (k === "k") { e.preventDefault(); link(); return; }
      if (k === "s") { e.preventDefault(); flush({ force: true }); return; }
    }
    if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
      const v = t.value, a = t.selectionStart;
      const start = v.lastIndexOf("\n", a - 1) + 1;
      const line = v.slice(start, a);
      const m = /^(\s*)(- \[[ xX]\] |- |\* |(\d+)\. |> )/.exec(line);
      if (m) {
        e.preventDefault();
        if (line.trim() === m[2].trim()) { t.setRangeText("", start, a, "end"); changed(t); return; }
        let next = m[2];
        if (m[3]) next = `${Number(m[3]) + 1}. `;
        if (next.startsWith("- [")) next = "- [ ] ";
        t.setRangeText("\n" + m[1] + next, a, t.selectionEnd, "end");
        changed(t);
      }
    } else if (e.key === "Tab") {
      const v = t.value, a = t.selectionStart;
      const start = v.lastIndexOf("\n", a - 1) + 1;
      if (/^\s*(- |\* |\d+\. )/.test(v.slice(start))) {
        e.preventDefault();
        if (e.shiftKey) { if (v.startsWith("  ", start)) { t.setRangeText("", start, start + 2, "preserve"); t.setSelectionRange(a - 2, a - 2); } }
        else { t.setRangeText("  ", start, start, "preserve"); t.setSelectionRange(a + 2, a + 2); }
        changed(t);
      }
    }
  }
  // The preview; clicking a checklist box ticks it in the text.
  function preview(node: HTMLElement) {
    const { body } = splitFront(ed.text);
    node.replaceChildren(dsurfMarkdown(body, (u) => api("open_url", { url: u, new_tab: true })));
    [...node.querySelectorAll<HTMLElement>("li.task .box")].forEach((b, i) => {
      b.style.cursor = "pointer";
      b.onclick = () => {
        let n = -1;
        const off = ed.text.length - body.length;
        const nb = body.replace(/^(\s*[-*] )\[([ xX])\]/gm, (m, pre, x) => { n += 1; return n === i ? `${pre}[${x === " " ? "x" : " "}]` : m; });
        ed.text = ed.text.slice(0, off) + nb;
        queue();
      };
    });
  }
  function more(e: MouseEvent) {
    e.stopPropagation();
    popMenu(e.currentTarget as Element, [
      ["Copy as Markdown", () => navigator.clipboard?.writeText(ed.text).then(() => toast("Copied"))],
      ["Make a task from this note", () => { api("task_add", { text: ed.title || "Note", extra: { notes: splitFront(ed.text).body.slice(0, 4000) } }); toast("Added to Tasks"); }],
      ["Open notes folder", () => api("notes_folder")],
      ["Delete note", () => { if (ed.old && confirm(`Move “${ed.title || ed.old}” to the trash?`)) { api("note_delete", { name: ed.old }); discard(); } }],
    ]);
  }
  function setMode(v: string) { nt.mode = v; persist(); }
</script>

{#if !nt.ed}
  <div class="nt-blank">
    <Icon name="notepad" cls="xl" /><div>Pick a note or start a new one.</div>
    <div class="muted">Ctrl+N new note · / search · Ctrl+B, Ctrl+I, Ctrl+K while writing</div>
    <button class="btn primary" onclick={(e) => { e.stopPropagation(); openNew(); }}><Icon name="plus" cls="sm" />New note</button>
  </div>
{:else}
  <div class="nt-top">
    <select class="input nt-folder" aria-label="Folder" value={ed.folder} onchange={(e) => { ed.folder = e.currentTarget.value; ed.dirty = true; flush({ force: true }); }}>
      {#each ["", ...((nt.H && nt.H.folders) || [])] as f (f)}<option value={f}>{f || "No folder"}</option>{/each}
    </select>
    <button class="icon-btn" class:on={fav} disabled={!ed.old} title={fav ? "Remove from favourites" : "Add to favourites"} aria-label={fav ? "Remove from favourites" : "Add to favourites"}
      onclick={(e) => { e.stopPropagation(); if (ed.old) api("note_favorite", { name: ed.old, on: !fav }); }}><Icon name={fav ? "star-fill" : "star"} cls="sm" /></button>
    <span class="grow"></span>
    <div class="seg">
      {#each [["write", "Write", "pencil-simple"], ["split", "Split", "columns"], ["preview", "Preview", "eye"]] as [v, label, icon] (v)}
        <button aria-pressed={nt.mode === v} onclick={() => setMode(v)}><Icon name={icon} cls="sm" />{label}</button>
      {/each}
    </div>
    <button class="icon-btn" title="Version history" aria-label="Version history" onclick={(e) => { e.stopPropagation(); if (ed.old) api("note_history", { name: ed.old }); }}><Icon name="clock-counter-clockwise" cls="sm" /></button>
    <button class="icon-btn" title="More" aria-label="More" onclick={more}><Icon name="dots-three" cls="sm" /></button>
  </div>
  {#if nt.unsaved}
    <div class="unsaved" role="alert"><Icon name="warning" cls="sm" /><span>Not saved: {nt.unsaved}. Your text is kept here.</span>
      <button class="btn small" onclick={() => flush({ force: true })}>Try again</button>
      <button class="btn small" onclick={() => navigator.clipboard?.writeText(ed.text).then(() => toast("Copied"))}>Copy text</button>
      <button class="btn small ghost" onclick={() => { if (confirm("Discard what was not saved?")) discard(); }}>Discard</button></div>
  {/if}
  <input class="nt-title" id="nt-title" placeholder="Title" aria-label="Title" bind:value={ed.title} oninput={queue}
    onkeydown={(e) => { if (e.key === "Enter") { e.preventDefault(); ta?.focus(); } }} />
  <!-- Tags: front matter ones can be removed; inline #tags stay in the text. -->
  <div class="tk-tags nt-tagrow">
    {#each tags as t (t)}
      <span class="tk-tag removable">#{t}{#if ft.includes(t)}<button class="tk-x" title="Remove {t}" aria-label="Remove {t}" onclick={(e) => { e.stopPropagation(); ed.text = setFrontTags(ed.text, ft.filter((x) => x !== t)); queue(); }}><Icon name="x" cls="sm" /></button>{/if}</span>
    {/each}
    <input class="tk-tagadd" placeholder="Add tag" aria-label="Add tag" bind:this={tagInput} bind:value={newTag}
      onkeydown={(e) => {
        if ((e.key === "Enter" || e.key === ",") && newTag.trim()) {
          e.preventDefault();
          const t = newTag.trim().replace(/^#/, "").toLowerCase();
          if (!ft.includes(t)) { ed.text = setFrontTags(ed.text, [...ft, t]); queue(); newTag = ""; }
        }
      }} />
  </div>
  {#if nt.mode === "preview"}<span></span>{:else}
    <div class="nt-tools" role="toolbar" aria-label="Formatting">
      {#each TOOLS as t, i (i)}
        {#if t === "|"}<span class="nt-sep"></span>
        {:else}
          {@const [icon, label, fn, glyph] = t}
          <button class="nt-tool" title={label} aria-label={label} onmousedown={(e) => e.preventDefault()} onclick={fn}>{#if /^H\d$/.test(icon) || glyph}<span class="g {glyph === 'B' ? 'b' : glyph === 'I' ? 'i' : glyph === 'S' ? 's' : ''}">{glyph || icon}</span>{:else}<Icon name={icon} cls="sm" />{/if}</button>
        {/if}
      {/each}
    </div>
  {/if}
  <div class="nt-body {nt.mode}">
    {#if nt.mode !== "preview"}
      <textarea aria-label="Note" class="nt-text" id="nt-text" placeholder="Write in Markdown…  # heading, - list, - [ ] to-do, **bold**" spellcheck="true" bind:this={ta} bind:value={ed.text} oninput={queue} onkeydown={onKey}></textarea>
    {/if}
    {#if nt.mode !== "write"}<div class="nt-preview md" {@attach preview}></div>{/if}
  </div>
  <div class="nt-foot">
    <span id="nt-status">{words} word{words === 1 ? "" : "s"} · {nt.unsaved ? "Not saved" : ed.dirty ? "Saving…" : ed.old ? "Saved" : "Not saved yet"}</span>
    <span class="grow"></span>
    <span class="muted">{ed.old ? (ed.folder ? ed.folder + " / " : "") + (ed.title || ed.old.split("/").pop()) + ".md" : ""}</span>
  </div>
{/if}
