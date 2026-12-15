<script lang="ts">
  // A button that asks once more before acting ("Delete" → "Sure?").
  let { label, ask, onconfirm, cls = "btn danger", disabled = false, title = "" }: {
    label: string; ask: string; onconfirm: () => void; cls?: string; disabled?: boolean; title?: string;
  } = $props();
  let armed = $state(false);
</script>

<button class={cls} {disabled} {title} onclick={() => (armed ? onconfirm() : (armed = true))}>{armed ? ask : label}</button>
