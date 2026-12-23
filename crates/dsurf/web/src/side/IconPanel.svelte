<script lang="ts">
  // Choose a space's or folder's icon: a symbol, an emoji or any letter.
  import { tick } from "svelte";
  import Icon from "../lib/Icon.svelte";
  import { api } from "../lib/bridge";
  import { sd } from "./state.svelte";

  const EMOJI: [string, string][] = [
    ["😀", "smile happy"], ["😎", "cool sunglasses"], ["🤓", "nerd study"], ["🥳", "party"], ["😴", "sleep"], ["🤖", "robot bot ai"],
    ["👻", "ghost"], ["👽", "alien"], ["💀", "skull"], ["🔥", "fire hot"], ["✨", "sparkles magic"], ["⭐", "star"],
    ["🌙", "moon night"], ["☀️", "sun day"], ["🌈", "rainbow"], ["⚡", "lightning fast"], ["❄️", "snow cold"], ["🌊", "wave sea"],
    ["🌱", "plant grow"], ["🌸", "flower blossom"], ["🍀", "clover luck"], ["🌲", "tree forest"], ["🍎", "apple fruit"], ["🍕", "pizza food"],
    ["☕", "coffee"], ["🍺", "beer"], ["🎂", "cake birthday"], ["🏠", "home house"], ["🏢", "office work building"], ["🏫", "school"],
    ["🏥", "hospital health"], ["🏦", "bank money"], ["🛒", "shopping cart"], ["✈️", "plane travel"], ["🚗", "car"], ["🚀", "rocket launch"],
    ["🚲", "bike"], ["⚽", "football soccer sport"], ["🏀", "basketball"], ["🎮", "game"], ["🎲", "dice"], ["🎯", "target goal"],
    ["🎨", "art paint design"], ["🎬", "film movie"], ["🎵", "music"], ["🎧", "headphones music"], ["📷", "camera photo"], ["📚", "books read"],
    ["📖", "book"], ["📝", "note write"], ["✏️", "pencil edit"], ["📌", "pin"], ["📎", "clip attach"], ["📅", "calendar date"],
    ["📊", "chart stats"], ["📈", "growth up"], ["💼", "briefcase work"], ["💰", "money"], ["💳", "card pay"], ["💡", "idea light"],
    ["🔧", "tool wrench"], ["🔨", "hammer build"], ["⚙️", "settings gear"], ["🧪", "test lab"], ["🔬", "science"], ["💻", "laptop code"],
    ["🖥️", "desktop computer"], ["📱", "phone mobile"], ["🔒", "lock secure"], ["🔑", "key"], ["🛡️", "shield"], ["🐛", "bug"],
    ["📦", "package box"], ["🗂️", "folder files"], ["📁", "folder"], ["📰", "news"], ["✉️", "mail email"], ["💬", "chat"],
    ["❤️", "heart love"], ["💙", "blue heart"], ["💚", "green heart"], ["💜", "purple heart"], ["🧡", "orange heart"], ["🖤", "black heart"],
    ["✅", "done check"], ["❗", "important"], ["❓", "question"], ["🏆", "trophy win"], ["🎁", "gift"], ["🐶", "dog"],
    ["🐱", "cat"], ["🦊", "fox"], ["🐼", "panda"], ["🦄", "unicorn"], ["🐝", "bee"], ["🐢", "turtle"],
  ];
  const target = $derived(sd.iconFor!);
  let kind = $state(sd.iconFor!.icon && !sd.iconFor!.icon.startsWith("ph:") ? "emoji" : "sym");
  let filter = $state("");
  let text = $state(sd.iconFor!.icon.startsWith("ph:") ? "" : sd.iconFor!.icon);
  let grid: HTMLDivElement;
  let filterEl: HTMLInputElement;
  const items = $derived.by(() => {
    const f = filter.trim().toLowerCase();
    return kind === "sym"
      ? dsurfIcons.SPACE.filter((n) => !f || n.includes(f)).map((n) => ({ v: "ph:" + n, title: n.replace(/-/g, " "), sym: n }))
      : EMOJI.filter(([, k]) => !f || k.includes(f)).map(([e, k]) => ({ v: e, title: k, sym: "" }));
  });
  function pick(v: string) {
    if (target.kind === "folder") api("set_folder_icon", { folder: target.id, text: v });
    else if (v) api("set_workspace_icon", { workspace: target.id, text: v });
    else return;
    sd.iconFor = null;
  }
  $effect(() => {
    tick().then(() => { grid.querySelector('[aria-pressed="true"]')?.scrollIntoView({ block: "nearest" }); filterEl.focus(); });
  });
</script>

<div id="icon-panel" class="card pop" role="dialog" aria-label="Choose an icon">
  <div class="head"><span>Choose an icon</span><span class="grow"></span><button class="mini" id="icon-close" aria-label="Close" onclick={() => (sd.iconFor = null)}><Icon name="x" cls="sm" /></button></div>
  <div class="icon-tools"><div class="seg" id="icon-kind">{#each [["sym", "Symbols"], ["emoji", "Emoji"]] as [v, name] (v)}<button data-v={v} aria-pressed={kind === v} onclick={() => (kind = v)}>{name}</button>{/each}</div>
    <input aria-label="Filter icons" id="icon-filter" class="input" spellcheck="false" placeholder="Filter" bind:value={filter} bind:this={filterEl}
      onkeydown={(e) => { if (e.key === "Enter") { e.preventDefault(); (grid.querySelector("button") as HTMLElement | null)?.click(); } if (e.key === "Escape") sd.iconFor = null; }} /></div>
  <div id="icon-grid" bind:this={grid}>
    {#each items as it (it.v)}<button title={it.title} aria-pressed={target.icon === it.v} onclick={() => pick(it.v)}>{#if it.sym}<Icon name={it.sym} />{:else}<span class="emoji">{it.v}</span>{/if}</button>{/each}
    {#if !items.length}<div class="muted">No match</div>{/if}
  </div>
  <div class="foot"><button class="btn ghost" id="icon-default" hidden={target.kind !== "folder"} onclick={() => pick("")}>Default</button><input aria-label="Emoji or letters" id="icon-text" class="input" maxlength="2" placeholder="Emoji or letter" bind:value={text} onkeydown={(e) => { if (e.key === "Enter" && text.trim()) pick(text.trim()); }} /><button class="btn" id="icon-use" onclick={() => { if (text.trim()) pick(text.trim()); }}>Use</button></div>
</div>
