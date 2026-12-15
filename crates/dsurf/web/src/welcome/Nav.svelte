<script lang="ts">
  import { onMount } from "svelte";
  import { STEP_COUNT } from "./steps";
  import { wel } from "./state.svelte";

  let { left, right }: { left: [string, () => void]; right: [string, () => void] } = $props();
  let go: HTMLButtonElement;
  onMount(() => { setTimeout(() => go.focus(), 0); });
</script>

<div class="wnav">
  <div class="steps">{#each Array(STEP_COUNT) as _, i (i)}<i class={i === wel.step ? "on" : ""}></i>{/each}</div>
  <span class="grow"></span>
  <button class="btn" onclick={left[1]}>{left[0]}</button>
  <button class="btn primary big-btn" bind:this={go} onclick={right[1]}>{right[0]}</button>
</div>
