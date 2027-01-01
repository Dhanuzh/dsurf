<script lang="ts">
  import Toggle from "../ui/Toggle.svelte";
  import Seg from "../ui/Seg.svelte";
  import Select from "../ui/Select.svelte";
  import TextPref from "../ui/TextPref.svelte";
  import { app } from "../state.svelte";
</script>

<h2>When dsurf starts</h2>
<div class="group">
  <Seg key="startup" title="Open" options={[["restore", "Previous session"], ["home", "Home page"], ["blank", "Blank page"]]} />
  <TextPref key="home_url" title="Home page" placeholder="https://" />
</div>
<h2>How much dsurf shows</h2>
<div class="group">
  <Seg key="level" title="Made for" desc="Simple hides Work and the extra buttons. Nothing is removed: the command bar (Ctrl+K) finds all of it." options={[["simple", "Simple"], ["work", "Work"], ["dev", "Developer"]]} />
  <Seg key="outside_links" title="Links from other programs open in" options={[["tab", "A tab"], ["little", "A little window"]]} />
</div>
<h2>Your day</h2>
<div class="group">
  <Toggle key="meeting_notes" title="Open a note when you join a meeting" desc="With its title, time and people, from the Join button of a calendar meeting. Kept in the Meetings folder of your notes." />
  <Toggle key="call_quiet" title="Quiet during calls" desc="Task and focus alerts wait until the call is over." />
  <Select key="day_summary_hour" title="Offer a summary of the day" desc="Tasks done, tabs still open and tomorrow's first meeting. Also in the command bar: “Your day”." options={[[0, "Never"], ...[15, 16, 17, 18, 19, 20, 21, 22].map((h) => [h, new Date(2000, 0, 1, h).toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" })] as [number, string])]} />
</div>
<h2>Downloads</h2>
<div class="group">
  <TextPref key="download_dir" title="Save files to" desc={`Empty = ${app.D.about.downloads_default}`} placeholder={app.D.about.downloads_default} />
  <Seg key="download_sort" title="Sort downloads into folders" options={[["", "No"], ["type", "By kind of file"], ["site", "By site"]]} />
  <Toggle key="download_animation" title="Animate new downloads" desc="A dot flies into the downloads list." />
</div>
