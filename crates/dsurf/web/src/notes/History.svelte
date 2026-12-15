<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import { api } from "../lib/bridge";
  import { flush, nt, splitFront, toast } from "./state.svelte";

  const h = $derived(nt.hist!);
  let picked = $state<number | null>(null);
  const close = () => { nt.hist = null; nt.version = null; picked = null; };
  function restore() {
    const v = nt.version;
    const ed = nt.ed;
    if (!v || !ed || ed.old !== v.name) return;
    ed.text = v.text;
    ed.dirty = true;
    flush({ force: true, snapshot: true }); // the current text is kept as a version first
    close();
    toast("Restored. The text it replaced is in the history.");
  }
</script>

<div id="modal" class="nt-modal" role="dialog" aria-modal="true" tabindex="-1" onclick={(e) => { if (e.target === e.currentTarget) close(); }} onkeydown={() => {}}>
  <div class="card" id="modal-card">
    <div class="nt-mhead"><h3>Version history</h3><span class="grow"></span><button class="icon-btn" title="Close" aria-label="Close" onclick={(e) => { e.stopPropagation(); close(); }}><Icon name="x" cls="sm" /></button></div>
    <div class="nt-mbody">
      <div class="nt-versions">
        {#each h.list as v (v.at)}
          <button class="nt-ver" class:on={picked === v.at} onclick={() => { picked = v.at; api("note_history_read", { name: h.name, at: v.at }); }}>
            <span>{new Date(v.at * 1000).toLocaleString(undefined, { month: "short", day: "numeric", hour: "numeric", minute: "2-digit" })}</span><span class="muted">{v.words} words</span>
          </button>
        {/each}
      </div>
      <div class="nt-vview md">
        {#if nt.version}
          <button class="btn primary small" onclick={(e) => { e.stopPropagation(); restore(); }}><Icon name="arrow-counter-clockwise" cls="sm" />Restore this version</button>
          {#key nt.version}<div class="md" {@attach (node) => { node.replaceChildren(...dsurfMarkdown(splitFront(nt.version!.text).body, () => {}).childNodes); }}></div>{/key}
        {:else}
          <div class="muted">{h.list.length ? "Pick a version to see it." : "No earlier versions yet. dsurf keeps one every 10 minutes while you edit (the last 20)."}</div>
        {/if}
      </div>
    </div>
  </div>
</div>
