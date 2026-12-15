<script lang="ts">
  import Toggle from "../ui/Toggle.svelte";
  import Seg from "../ui/Seg.svelte";
  import TextPref from "../ui/TextPref.svelte";
  import { app } from "../state.svelte";
</script>

<h2>When dsurf starts</h2>
<div class="group">
  <Seg key="startup" title="Open" options={[["restore", "Previous session"], ["home", "Home page"], ["blank", "Blank page"]]} />
  <TextPref key="home_url" title="Home page" placeholder="https://" />
</div>
<h2>Downloads</h2>
<div class="group">
  <TextPref key="download_dir" title="Save files to" desc={`Empty = ${app.D.about.downloads_default}`} placeholder={app.D.about.downloads_default} />
  <Toggle key="download_animation" title="Animate new downloads" desc="A dot flies into the downloads list." />
</div>
