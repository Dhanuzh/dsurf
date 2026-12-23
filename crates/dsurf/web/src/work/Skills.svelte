<script lang="ts">
  import { api } from "../lib/bridge";

  let { skills, onclose }: { skills: { name: string; text: string }[]; onclose: () => void } = $props();
  // svelte-ignore state_referenced_locally
  let draft = $state(skills.map((s) => ({ ...s })));
  let list: HTMLDivElement;
</script>

<div id="skills-dlg" class="skills-dlg" role="dialog" aria-modal="true" aria-label="Skills">
  <div class="card">
    <div class="sk-head"><b>Skills</b><span class="muted">Your methods for a Work: how to research and what the result should look like.</span></div>
    <div id="sk-list" bind:this={list}>
      {#each draft as s, i (i)}
        <div class="sk-row">
          <div class="top"><input aria-label="Method name" placeholder="Name, e.g. Compare options" maxlength="60" bind:value={s.name} /><button class="btn small" type="button" onclick={() => draft.splice(i, 1)}>Remove</button></div>
          <textarea aria-label="The method" maxlength="2000" placeholder="The method: what to check, and what the result should look like." bind:value={s.text}></textarea>
        </div>
      {/each}
    </div>
    <div class="sk-foot">
      <button class="btn small" id="sk-add" type="button" onclick={() => { draft.push({ name: "", text: "" }); setTimeout(() => { const n = list.querySelectorAll("input"); if (n.length) n[n.length - 1].focus(); }, 0); }}>Add a skill</button>
      <span class="grow"></span>
      <button class="btn small" id="sk-cancel" type="button" onclick={onclose}>Cancel</button>
      <button class="btn primary small" id="sk-save" type="button" onclick={() => { api("work_skills_save", { skills: draft.filter((s) => s.name.trim() && s.text.trim()) }); onclose(); }}>Save</button>
    </div>
  </div>
</div>
