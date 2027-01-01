# Changelog

## 0.0.29 (2027-01-01)

### With your code (dcode-ai)
- **A space for a project**: link a space to a code folder. Open that folder in dcode-ai and dsurf shows its space.
- **Fix this**: click what is broken on a local site. dcode-ai gets the element, a picture of it, the console errors and the failed requests. The sidebar counts a local page's errors; one click sends them.
- **Send** a page, a ticket or selected text to dcode-ai, with your own words.
- **Before and after**: when a run changed how a local site looks, see both under one slider.
- **Attempts side by side**, when dcode-ai serves two to four of them.
- **Answer its questions in either place**, the terminal or dsurf, and carry a session from one to the other.
- **Notes, tasks and decisions** of a project, as plain files in its folder that dcode-ai reads and writes too.
- **Local servers**: what runs on which port, in which project, with Open and Stop.
- **Separate test logins** for a project's space.
- What a page says always goes along marked as untrusted, and only to a dcode-ai that promises to ask before it runs anything. This part needs the next dcode-ai release.

### Find and follow
- **Find anything** (Library, or the command bar): history with the text of pages, bookmarks, tabs, notes and tasks in one search. Related words count: "cost" finds "pricing". **Ask with sources** lets the agent answer from them, with a number for each source.
- **A part of a page on its tab**, always current, such as a build's state. Or have dsurf look every 15 minutes, hour or day and tell you when it changes. (Right-click a tab, This page. The tab has to stay open.)
- **Prepare** for a meeting: what you have about it.
- **Summaries that fit**: risks for a pull request, steps for documentation, decisions for a discussion, chapters for a video.

### Your way
- **Lock a space** with Windows Hello. It locks again when you leave it. (It hides the space from people at your computer; it does not encrypt it.)
- **Folders in folders**, buttons for each page of a split view, and playback speed on the sound card, also for picture-in-picture.
- **Make a site an app** in the Start menu, with its own window.
- **Links from other programs in a little window** (Settings › Startup).
- **Your own JavaScript for a site**, next to its colours and CSS.
- **Simple, Work or Developer** at the first start and in Settings › Startup: how much dsurf shows.
- **Use a model on this computer when one runs** for questions about pages (Settings › AI Agent).

### Tabs
- **Pick several tabs**: Ctrl+click, or Shift+click for all between. Close, move, put in a folder, pin, mute, copy links or save them in one step; drag them together. (Ctrl+click used to open a split view: that is now "Show side by side" in the menu, or drag a tab onto the page.)
- **Undo** for closed tabs, and for deleted spaces, folders, bookmarks, tasks and notes. Ctrl+Shift+T puts a tab back where it was: same space, same folder, same place.
- **Paste a list of links** into the command bar or the Start page: dsurf offers to open them all, in a folder if you want.

### Search
- **Your own Tab searches**: type a short word, press Tab, search that site. Add them in Settings › Search, or search on a site and run "Add Tab search for this site".

### Smoother
- **The top bar slides down over the page** like a drawer. The page stays where it is, and the bar also comes down while you drag the window.
- **New loading look**: a soft light in the grip at the top, a comet around the tab's icon, and an address bar that fills with a glowing front.

### Moving in
- **Import from Arc is easier to find** (command bar and menu), and its folders stay folders.

### AI
- **One switch turns AI off** (Settings › AI Agent, or during setup): its buttons disappear, nothing of it runs, and connected tools are refused.

### Lighter
- **The Start page kept ready for your next tab now rests**, and uses about a third of the memory it did.

### Fixed
- Tabs closed in a private window could still be reopened after that window was closed. They are forgotten now.

## 0.0.28 (2026-12-31)

### Smoother
- **A new tab opens complete**: the Start page is made ready beforehand, so nothing pops in after the tab shows (it took about a fifth of a second before).

### Safer
- **Warning before dangerous sites**, from two public lists that dsurf downloads twice a day. The addresses you visit are not sent anywhere.
- **Warning for lookalike addresses** such as `paypa1.com`.
- **Secure connection first**: dsurf tries https, and asks before it opens a site that has none. Local addresses are left alone.
- **Forget this site** (command bar): its cookies, stored data, history, permissions and zoom, in one step.
- Settings › Privacy opens the Windows setting for private DNS. (WebView2 has no switch of its own for it.)

### On the page
- **Highlight text** (right-click, or the command bar). Highlights are there again on your next visit, and can become a note.
- **Fill in my details**: name, address, email and phone from Settings › Your Details, into empty fields you can see, only when you ask.
- **Read later works offline**: the text of the article is saved with it.
- **Find in open tabs**: words in any open tab, in the Library.
- **Screenshot: cut out, draw, blur** before you save or copy it.

### Tabs and downloads
- **Sound list** (Settings › Open Tabs): every tab that plays, with its own volume.
- **Processor use per tab**, next to its memory. dsurf still closes and pauses nothing by itself.
- **Site rules by hand**: "always open this site in this space", in Settings › Spaces.
- **Downloads in folders** by kind of file or by site, if you want.

### Your day
- **Joining a meeting opens a note** with its title, time and people (off with one switch).
- **Quiet during calls**: task and focus alerts wait until the call is over.
- **Your day**: tasks done, tabs still open and tomorrow's first meeting; dsurf can offer it at an hour you choose.

### Easier to read
- **dsurf's text size** now changes all of its screens, up to 20 px.
- **Windows contrast themes** are supported.
- **Tamil, Hindi, Spanish, French and German** for the most used words of dsurf's screens (Settings › Look and Feel). The rest stays in English for now.

## 0.0.27 (2026-12-24)

### Default browser
- **Fixed: Windows could ask which app opens a link, with dsurf missing from the list**, even though dsurf was your default browser. It happened when dsurf's entries in the Windows registry were gone, for example after an uninstall and a new install. dsurf now checks them each time it starts and puts them back. Which browser is your default stays your choice.
- dsurf shows up in Windows' list of browsers after its first start, without a click on *Make dsurf the default*.
- Settings › About says that dsurf is the default only when links really open in it.

## 0.0.26 (2026-12-23)

### Downloads
- **Real progress**: percent, speed and time left, in the sidebar and in the Library. Until now the bar stood at a fixed 30% until the file was done.

### Nothing gets lost quietly
- **A note that cannot be saved stays on screen** with the reason and *Try again*. dsurf also tries again by itself, and the text is still there if you close Notes or dsurf.
- **dsurf tells you** when settings, bookmarks, tasks, calendars, open tabs or a backup could not be saved, and why.
- **A full disk no longer empties a note**: the new text replaces the old one only once it is complete.
- **Fixed: dsurf could refuse to open right after a crash or *End task***, closing again without a word while old web view processes held its files. It now clears its own leftovers and opens.
- **Safer in a power cut**: settings, bookmarks, tasks and notes are pushed all the way to the disk after each save.
- **Fixed: Settings did not show what had just changed** (sync status, for example) until you opened it again.
- **Fixed: a quick note from the Start page could rename or replace the note open in Notes.**

### Back up
- **Every week, by itself** (Settings › Import Data): an encrypted copy in a folder you choose; the last five are kept.
- **Your notes are in the backup now.** Before, it held only which notes were favourites. Task lists, saved tabs, site rules and schedules are in it too, and calendars when it is encrypted.
- **Every weekly backup is checked**: dsurf opens the finished file again and only then counts it as made.
- Restoring never drops a note: one that the backup changes keeps its current text under *Version history*.

### Saved tabs
- **Save the tabs of a space or a folder under a name and close them**, then open them all again with one click. In the sidebar menu, a folder's menu, the command bar and Library › Saved tabs. No tab is closed before the set is on disk.

### Notes about a page
- **Write a note on a page and see it when you come back**: the sidebar shows it under the address. Start one with *Note* in the site panel (the lock icon) or *New note about this page* in the command bar.

### Calendar
- **A meeting with a link is announced before it starts**, with a *Join* button: 1, 5 (the default) or 10 minutes ahead, or not at all. Choose on the Calendar page.

### Command bar
- `Ctrl+L` also finds **saved tabs** and the text of **notes about a page**.

### Keyboard and screen readers
- Controls that had no name for a screen reader have one now, and dsurf's messages are read out.
- Saved tabs, page notes and the weekly backup work with the keyboard alone, and the focus stays where you were.

### AI
- **Fixed: Translate failed with any provider but Claude.** It now uses the model you picked for OpenAI, Gemini, OpenRouter or a local model.

### Speed
- **Fixed: dsurf's sidebar used more and more memory the longer it ran.** Every click and command left a little behind.
- dsurf starts about 0.1 s faster: its two web view groups start side by side.

### Under the hood
- The self-test now opens every Settings page and tries the commands of the command bar, and a script error on any dsurf page fails it.
- New tests end dsurf by force while it saves, and update a profile from older versions, and check that nothing is lost.
- Each release is compared with the five before it, with a warning when it is slower or heavier.

## 0.0.25 (2026-12-22)

### Calls are safe from a stray click
- **In a call**: a tab in a meeting, or using your microphone, camera or screen, shows a green phone in the sidebar.
- **Closing asks first**: closing that tab, its window or dsurf asks before it ends the call. Tidy up, Close unpinned tabs and Close duplicates leave it alone.

### Open tabs under your control
- **Settings › Open Tabs** (also in the command bar) lists every open tab with its memory and when you last used it, heaviest first. Unload or close the ones you pick; dsurf does neither by itself.
- **Unused for a week**: the same page offers to close tabs you have not looked at for 7 days, and dsurf mentions it at most once every three days. Turn that off on the same page.
- **Last use is remembered** across restarts, for this and for *Close tabs you have not looked at for*.
- **Recently closed** keeps the last 100 tabs instead of 25.

### Pinned tabs stay put
- A link to another site in a pinned tab or Essential opens in a new tab. Sign-in links still open in place. Turn it off in Settings › Tab Management.

### Reading
- **Read this page aloud** is now a command, with a speed button (0.8× to 2×). Long paragraphs are read to the end.

### Back up and restore
- **Encrypt a backup with a password** when you make it (Settings › Import).
- **Fixed: Restore did nothing with a real-size backup.** Anything over about 50 KB never reached dsurf.
- Backups go to the download folder you chose, not always to Downloads.

### Fixes
- **Long notes are saved.** A note over about 50 KB was not saved, and nothing said so. The same limit is gone for every other long text you save in dsurf.
- **Pausing a download no longer ends it.** Pause marked it as failed, with no way to resume.
- **Mute other tabs** also reaches tabs that play sound without a media player, such as calls and games.
- A command that opens one page of Settings goes there even when Settings is already open.

## 0.0.24 (2026-12-22)

### Background tabs really stay awake
- **Meetings and chats in a background tab keep going at full speed.** With tab sleep off (the default), the browser engine still slowed a hidden page after a few seconds, down to one step a minute, and dsurf trimmed its memory after 5 minutes. Neither happens any more.
- **Nothing is unloaded when memory is full** while tab sleep is off. Before, dsurf still unloaded idle tabs when the PC was very low on memory.
- **Tabs from last time load by themselves** after dsurf starts, one after another, instead of staying grey until you click them. If memory is nearly full, the rest wait.
- **With tab sleep on**, a tab playing any sound (a call inside a frame, too) or on a site you let use the microphone is never paused or unloaded.
- dsurf uses more memory this way. To save memory, turn on Settings › Tabs › Put background tabs to sleep, then restart dsurf.

## 0.0.23 (2026-12-22)

### Sites remember how you like them
- **Zoom per site**: zoom a site in or out once and dsurf uses that zoom whenever you open it again; reset it to go back to 100%.
- **Dark mode for any site**: command bar › *Dark mode for this site* shows a site without its own dark theme dark, with pictures and video left as they are. Turn it off the same way, or remove the site in Settings › Privacy › Dark sites.

### Tabs
- **Find a tab by what is on its page**: the Ctrl+L search also matches the text of your open tabs, not only their titles and addresses.
- **Already open**: opening a page that is open in another tab offers *Switch to it*.
- **Mute other tabs** (tab menu and command bar) silences every other tab playing sound.
- **Group this site's tabs in a folder** (tab menu and command bar) gathers the loose tabs of a site into one folder named after it.

### Privacy and safety
- **Clear cookies when dsurf closes** (Settings › Privacy › Cookies), with a list of sites that stay signed in. If dsurf could not do it while closing (Alt+F4, shutdown), it does it as it next starts.
- **Password on a page that is not secure**: on a plain `http` page with a password field, dsurf warns that what is typed there can be read on the network.

### Downloads
- **Pause and resume** a download from the sidebar or the Downloads page.

### Agent
- **Summarize this page** (Ctrl+Shift+U) and **Ask about this page…** in the command bar.

### Back up and restore
- Settings › Import › **Back up dsurf** puts your settings, bookmarks, spaces and open tabs, notes, tasks, chats and history in one file in Downloads; **Restore** puts a backup back when dsurf next starts. Passwords are not in it (they stay in your system keychain).

### Already there
- Hover a tab for a preview, picture in picture (Ctrl+Shift+]), copy a clean link, full-page screenshots, PDF and image viewing, and site permissions (Settings › Privacy) were already in dsurf.

## 0.0.22 (2026-12-21)

### Sign-in popups in a dsurf window
- "Sign in with Google / Microsoft / GitHub" and payment popups now open in a small dsurf window, sized as the site asks, instead of WebView2's plain one. Shields and saved-password fill work inside it, and it closes itself when the site is done. If that window cannot be made in time, the plain popup opens instead, so sign-in always works.

### Smoother tab switching
- **Recent tabs stay ready**: a background tab keeps its drawn page and full memory for 5 minutes (it was 3 seconds), so going back and forth between tabs no longer has to repaint the page.
- **No white flash on dark sites**: when you leave a tab, dsurf remembers the page's background colour, so any frame shown before it paints again is that colour, not white.

## 0.0.21 (2026-12-21)

### Tabs stay awake
- **Background tabs are no longer put to sleep by default**, like Firefox and Safari: meetings, chats, mail and music keep running however long you are away from their tab. dsurf only unloads tabs you have not used when Windows is very low on memory, and never one with a call, microphone, camera, sound, picture-in-picture or notifications.
- If you prefer to save memory, turn on **Settings › Tabs › Put background tabs to sleep**; the pause time, memory mode and keep-awake sites are there.

### Fixed
- **Sign-in popups work.** "Sign in with Google / Microsoft / GitHub" and payment popups opened as a plain new tab, so the site lost track of them and said the popup was blocked or never finished signing in. They now open as a small popup window, as in Chrome, and hand the result back to the page. Links that open a new tab still open a tab.
- **A page that crashes or hangs in front of you** now shows a message with **Reload** (a fresh page view) and **Close tab**, instead of an error page.

### Updates
- When a new dsurf has downloaded, its message now has **What's new**: the new version's notes, with **Restart now**, before you install it.

### Smaller things
- The agent panel starts loading when the pointer reaches its button, so even the first open is quick.
- A page crash leaves a short note (site and reason only) in the crash notes folder on your computer; nothing is sent anywhere.

## 0.0.20 (2026-12-21)

### Fixed
- **YouTube is no longer blank with the full uBlock lists.** 0.0.19 fixed it for the scripts coming back in a different order, but with uBlock's lists the ad blocker also returns a slightly different *set* of YouTube scripts on each call, so dsurf still restarted the page again and again. Each site's script is now worked out once and kept, and a page is restarted at most once every 5 seconds whatever happens.

### Tabs: paused before unloaded
- **Background tabs are paused first** after your "Pause background tabs after" time (never sooner than you chose; 30 minutes by default). Pausing uses the same feature as Edge's sleeping tabs: most of the tab's memory is freed and it comes back instantly, without a reload.
- **Unloaded only much later**: a paused tab is unloaded (reloads when opened) after three times that time, or sooner only when the PC is low on memory.
- **Your two most recent background tabs always stay ready**, along with tabs showing picture-in-picture and sites you allow to send notifications (mail, chat), so they keep notifying.
- **Background tab memory** in Settings › Tabs: Save memory, Balanced or Keep ready.
- **Always keep awake**: a list of sites in Settings › Tabs whose tabs are never paused or unloaded.
- dsurf now also listens to Windows' own low-memory signal.
- A background tab whose page crashed (often Windows taking memory back) goes quietly to sleep and reloads when you open it, instead of showing an error.
- Paused tabs have a slightly quieter icon in the sidebar; hovering says whether a tab is paused or asleep.

### Lighter
- The page view dsurf keeps ready for your next new tab is let go after 3 minutes without browsing (it holds a web process); the next new tab makes another.

## 0.0.19 (2026-12-20)

### Fixed
- **YouTube showed a blank page in a new tab.** Shields' script for YouTube came back in a different order each time, so dsurf thought it had changed and restarted the page again and again. dsurf now compares the script by content, restarts a page at most once, and waits for the cancelled load to finish first.

### Faster
- **Agent panel opens in about 25 ms** (was about 70 ms, or half a second right after start), and **Tasks & Notes in about 18 ms**: if you have used them before, dsurf gets them ready about 2 seconds after start instead of 4.
- The keyboard moves to the panel right after it is drawn, instead of holding up the drawing (about 45 ms saved).

## 0.0.18 (2026-12-20)

### New
- **What's new page**: after dsurf updates itself, the release notes open in a tab, so you can see what changed without going to GitHub. Open it any time from the command bar ("What's new"). Earlier versions are folded underneath.

### Back
- **Memory per tab**: hover a tab to see how much memory it uses (from 0.0.15, held back since). The crash on GitHub's Windows test machines is found and fixed: dsurf let go of WebView2's list of a process's frames while still reading it, which some WebView2 versions don't allow.

### Faster
- **Switching between the agent panel and Tasks & Notes is instant**: each keeps its own panel, loaded once, instead of reloading the page every time you switch (about 200 ms before).

### Fixed
- A shortcut pressed while the window frame has the keyboard (for example F5 just after a pop-up closes) could be read with a modifier held, right after the PC was unlocked, and do nothing. dsurf now reads the keys the way the frame received them.

### Under the hood
- Window, page and developer commands moved out of `browser.rs` into their own files (about 1,050 lines).
- The README is shorter and tidier.

## 0.0.17 (2026-12-19)

### Smoother
- **Tab switching in step**: when you click a tab, the sidebar marks it current at once and the page follows. With Ctrl+Tab and other keyboard switches, the page waits until the sidebar has drawn the new tab (about 20–40 ms, never more than 100 ms), so the page and the highlight change together.
- **Site icons without pop-in**: dsurf keeps the icon picture WebView2 already has and saves one per site. The sidebar draws it straight away, also right after a restart, instead of downloading `favicon.ico` again. Icons from private windows and the agent's window are not saved.
- **No colour flash at start**: windows open in your theme's colour from the last run instead of dark first.
- Hover colours change in 70 ms (was 110 ms); the highlight slides between tabs on a springier curve (when animations are on).

### Polish
- Corners and text sizes use one named scale everywhere (about 200 corners and 130 text sizes changed), so screens match.
- Menus behave like native ones: Home/End, PageUp/PageDown, Tab and the first letter of an item move the selection; greyed items are skipped; Esc in a submenu goes back one level; Space chooses in the page menu. Closing a sidebar menu with Esc gives the keyboard back to where it was, or to the page.

## 0.0.16 (2026-12-17)

0.0.15 was tagged but never published: a test crash on GitHub's Windows machines held it back. Everything it had is here, except memory per tab.

### Faster
- **Command bar (Ctrl+L / Ctrl+K) and right-click menu**: their glass windows are shown once and then only cloaked and uncloaked. Showing the bar's window took 15–21 ms and now takes under 1 ms. Closing took 20–30 ms and now takes a few ms.

### Smoother
- **Switching spaces**: the old tab list slides out while the new one slides in, and the space colours cross-fade (View Transitions).
- **New setting: Animations** (Settings › Look): Follow Windows, Always or Off. If Windows' "Animation effects" is off, which is common on work PCs, dsurf's own screens used to show no motion at all. "Always" turns it on for dsurf without changing Windows. Websites still follow Windows.

### Fixed
- Back, Forward and Reload in the glass right-click menu sometimes did nothing when the page had not taken the keyboard back in time. dsurf now does these three itself.

### Under the hood
- Control socket: hello reports version/features, ping, tab.closed event, loading events for attached agents (faster dcode-ai browser steps).
- Tab and folder housekeeping commands moved out of `browser.rs` into their own file.
- The selftest no longer fails now and then at the glass menu step (4 of 4 passes in a row).

## 0.0.14 (2026-12-17)

### Faster
- **New tab opens in ~15–35 ms** (was 150–220 ms): a Start page is made ready ahead of time, as pages already were.
- **Agent panel opens in ~20 ms** the first time too (was ~110 ms), for people who have used it before: dsurf loads it in the background when you are not busy. People who never open it don't pay the memory.
- **Quicker start**: the command bar's window and the bookmarks strip are built once dsurf is idle instead of while the first page loads (sidebar ready about 0.2–0.3 s sooner).
- Ready-made views are also prepared while you are in another app, not only when the whole PC is idle.

### Smoother
- The command bar (Ctrl+L / Ctrl+K) eases in when it opens and fades out when it closes, the right-click menu's items ease in, the agent panel slides in, and the reload button turns into stop.
- Reader view fades out when closed.

### Improved
- **Reader view**: line width (narrow, medium, wide), serif or sans font, and **Read aloud** with the paragraph being read highlighted. Text size, width and font are remembered (in dsurf, not on the site). The article text no longer sits indented from its title.
- **Agent setup finds a model on this computer**: if Ollama or LM Studio is running, one click uses it (free, and nothing leaves the computer).
- **Add calendar** row in the sidebar while no calendar is added (✕ hides it for good).
- PRIVACY.md lists search suggestions and calendar downloads; new SECURITY.md says how to report a security problem.

### Fixed
- Closing reader view by running it again left its Esc handler behind, which then swallowed Esc on that page.

## 0.0.13 (2026-12-15)

### Changed
- **Every screen is now Svelte + TypeScript**: the sidebar, the command bar (Ctrl+L), Start page, Tasks, Notes, Library, Agent Center, the agent panel, Work, Calendar, Focus, Boost, the bookmarks bar, the welcome tour and the small pickers. They look and work the same; only the small shared helpers (icons, theme, Markdown, dates) and the split divider stay plain.

### Fixed
- **Start page tiles show the site's real icon** for sites whose icon is not at `/favicon.ico` (SharePoint, Atlassian and similar): dsurf remembers the icon each site reports.
- Closed tabs no longer stay half-faded in the sidebar when the window was hidden as they closed.

## 0.0.12 (2026-12-15)

### New
- **Search like Zen in the command bar and on the Start page.** Type a site's short name (`yt`, `gh`, `wiki`, `amz`, 23 in all) and press Tab to search that site; or type `yt cats` and press Enter. Typing a site you visit fills in its address as you type (→ or End keeps it). The bar learns which result you pick for what you type and puts it on top. Prefixes narrow the list: `%` tabs, `*` bookmarks, `^` history. Tab on an empty bar lists the commands.
- **Ctrl+N / Ctrl+P** move up and down the command bar and Start page lists (they no longer open a new window there).
- **Loading light** on the grip at the top of the page while a page loads.

### Changed
- **Black glass is the default look**: dark theme, black style, glass on. The dark styles are now named Black, Grey and Colorful. Existing settings switch once from Automatic/Grey to Dark/Black; pick them again in Settings › Look and Feel if you prefer.
- **Settings is rebuilt in Svelte + TypeScript.** It looks and works the same. This is the first dsurf screen moved off hand-written HTML/JS; the others follow one at a time.
- The command bar remembers what you typed for 45 seconds if you close it without picking anything.

### Fixed
- Tabs inside folders were missing from command-bar search.

## 0.0.11 (2026-12-14)

### Changed
- **Smoother everywhere.** Measured on dsurf's main thread (anything over 16 ms drops a frame):
  - **Tab switching: 40–270 ms → 6–8 ms.** Every layout pass re-applied the window's glass backdrop (restarting the blur and repainting the window) and re-sent every view's size and visibility, several times per switch. Now one pass, and only what changed is sent. The tab you leave is hidden a moment later, under the new one, and trims its memory a few seconds after that.
  - **New tabs open about 4× faster (150 ms → 35 ms)**: a page view is made ahead of time when you are not using the mouse or keyboard, and the next new tab takes it.
  - **Sidebar redraws 2–5 ms** (was 10–18 ms): unchanged lists are left alone, and a tab row is no longer rebuilt each time an ad is blocked (its icon flickered while pages loaded). Tab rows no longer each take their own GPU layer.
  - Page title and address updates 3 ms (was up to 16 ms).

## 0.0.10 (2026-12-14)

### New
- **Always allow** on dcode-ai's approval cards (agent panel, Inbox, Agent Center and the approval pop-up): dcode-ai remembers the answer and stops asking for that kind of browser action.
- **Copy button on code blocks** in agent answers and Work results, with the language shown in a header.

### Changed
- **Ctrl+Tab switcher** is now a list, one row per tab (icon, title, site), sorted by recent use. It fits the window at any size; long titles end in "…", and a tab with no title yet shows its site and page instead of a raw URL.
- **Smoother browsing**: history, page text, bookmarks and the session are saved on a background thread, so the browser no longer stutters after page loads (a large history took noticeable time to write). dsurf waits for pending saves before it quits.

### Fixed
- Tabs on sites that change their own address (YouTube, DuckDuckGo) kept the URL as their title; they now show the page title.
- Code blocks in the agent panel ran off the right edge, and the language label covered the code.

## 0.0.9 (2026-12-13)

### New
- **Find pages by what was on them**: history search (Ctrl+L, the Start page) also finds pages by words in their text, not just the title or address. Kept compressed on this computer, never for private windows, and cleared with your history.
- **Whole-page screenshot and Save as PDF** (Ctrl+K).
- **Reading list**: "Read later" (a tab's menu or Ctrl+K) saves a page; Ctrl+K › Reading list opens them. It is a bookmarks folder, so it shows in the Library too.
- **Compare my open tabs** (agent panel): the agent reads up to six pages in your space and compares them in a table, with which fits best. Also new: "Find key dates and deadlines".
- **Site permissions** in Settings › Privacy: every site you allowed or blocked the camera, microphone, location, notifications and so on, with Allow / Block / Ask again.
- **All shortcuts at a glance**: Ctrl+/ lists every keyboard shortcut, your own keys included; type to filter, Enter runs one.
- **Crash notes**: if dsurf crashes, a note about it is saved on this computer (nothing is sent), and the next start offers to show it.
- Background tabs ask WebView2 to keep their memory low (the page keeps running; nothing is frozen).
- Releases now measure startup time and memory per tab and warn if a release got more than 10% slower.

- **Agent asks you** when it needs your choice or missing details: the question shows in the agent panel with buttons; it no longer guesses.
- **Agent shows its target**: the element it is about to click or type into glows for a moment first.
- **Cost per run**: the agent panel shows what a run cost at list prices next to the token count, and Settings › Agent has a **budget per run** that stops a task once reached.
- **Model menu** for Claude in Settings › Agent: Opus 5.5 (default), Sonnet 5.5, Haiku 5.5 and Fable 5.2 with their prices; **Fast mode** for Opus 5.5 (up to 2.5x faster answers at twice the price).
- **dcode-ai in the agent panel**: Pause / Continue (take over the tab; dcode-ai waits before its next page action or approval), cost per run and the budget limit (needs the dcode-ai release that reports usage), and the injection alert for pages it reads.
- **Pause / Continue** button in the agent panel while a run works.
- **Injection alert**: when a page hides text aimed at AI agents ("ignore previous instructions"), the agent panel warns you; the agent keeps following only your goal.

### Changed
- Agent gets past pop-ups and dead ends better: it closes cookie banners and sign-up walls first, scrolls for missing elements, and changes approach after a step fails twice. Error messages tell it what probably went wrong.
- Cached prompt tokens are counted as input, so token counts match the bill.
- **Faster agent steps**: the agent thinks hard on its first step and lighter on the clicks and typing after it, and waits less after each action (still waiting for real page loads).
- **Icons-only sidebar** (Settings › Layout, or Ctrl+K): a narrow strip of tab icons and buttons; hover a tab to see what it is.
- **Dark smoked glass by default.** Glass is a neutral dark tint with a hint of your space colour (no more purple wash), and dsurf's surfaces use the dark theme while glass is on, so text stays readable.

### Fixed
- The agent panel stops with a clear message when dsurf-mcp (the bridge dcode-ai uses) is missing, instead of dcode-ai opening Chrome.
- **Compact mode with glass**: the sidebar floating over the page is solid dark, so the page no longer shows through it, sharp and overlapping.
- Mouse gestures and the device-size preview held up in slower test runs.
- Two screenshots taken in the same second no longer overwrite each other.
- Steady tests for the screenshot and password-saving steps.

## 0.0.8 (2026-12-13)

### New
- **Search suggestions as you type** on the Start page and in the address bar (Ctrl+L), from your search engine (Google, Bing, DuckDuckGo, Brave, Ecosia), like other browsers. Off in Settings › Search; never in private windows.
- **Glass strength** slider in Settings › Layout, and glass on dsurf's own pages (Settings, Library, Notes…) and sidebar menus.
- **Glass right-click menu.** With glass on, a page's right-click menu is glass too, with all of Chromium's own items (Back, Refresh, Save image, Copy, Inspect…) and dsurf's. Arrow keys, Enter and Esc work; submenus open in place.
- **Move a tab to its own window**: drag it out of the sidebar and drop it outside dsurf, or right-click › Move to new window.
- **Drop things on the sidebar**: a link dragged from a page opens as a tab (in a folder if you drop it on one) with a "Bookmark it" button; an image is saved to Downloads; files from File Explorer open as tabs.
- **Paste copied files** (Ctrl+K): files copied in File Explorer go into the page, e.g. as attachments in mail and chat, or into an upload box.
- **Picture in picture** with Ctrl+Shift+] (or Ctrl+K): the page's video pops out into a small window that stays on top of other apps; again to bring it back. A playing video still pops out by itself when you switch tabs.
- **Mouse gestures**: hold the right mouse button and draw: ← back, → forward, ↑ new tab, ↓→ close tab, ↑↓ reload, ↓← reopen closed tab. A plain right-click still opens the menu. Off in Settings › Layout.
- **Work skills**: pick a method next to Start (Compare options, Find the best price, Research a topic, Plan a trip, or your own via "Edit skills…"); it shapes the plan and the write-up.
- **The agent remembers**: tell it "remember that …" and every later answer and Work keeps it in mind. See and edit the list in Settings › AI Agent.
- **Shared folders** through your cloud drive: Ctrl+K › New shared folder makes a folder of links in OneDrive (or Google Drive, Dropbox) › dsurf shared; share that file with your team in the drive. Ctrl+K › Add a shared folder adds one shared with you. Drop links on it to add them; everyone sees changes within half a minute.
- **Cast the screen** (Ctrl+K): opens Windows' wireless display picker. Sharing a screen, window or tab in Meet, Teams or Zoom on the web uses the usual picker. (Casting a single tab to Chromecast is not possible in WebView2.)
- **Sort tabs** by name, by site, by last use or in the order opened (right-click a space, or Ctrl+K).
- **Ctrl+Tab card switcher**: hold Ctrl and press Tab to step through cards of your tabs, most recent first; let go of Ctrl to switch. A quick Ctrl+Tab still flips between the last two tabs.
- **Split view asks which tab**: Ctrl+Shift+S puts a "Pick a tab" page on the other side, listing your tabs; click one, or type an address or search. Even with one tab open.
- **Swap split sides**: drag a split tab above its partner in the sidebar, right-click › Swap split sides, or Ctrl+K.
- **Your own Start page tiles**: "+" pins any site with your name for it; right-click a tile to rename or remove it. The address bar shows loading as a soft fill across the pill.
- **Device-size preview for developers**: Ctrl+Shift+M shows the page as a phone, a tablet or a laptop (with touch and a mobile browser name for phone and tablet), and back.
- **Richer first-run tour**: a "Make it yours" step (glass, mouse gestures, a calendar link) and the new shortcuts.
- **Glass command bar.** On Windows 11 the Ctrl+K / Ctrl+L bar is glass too: the page and desktop blur through it. The bookmarks strip at the top is see-through like the frame around it.

### Testing
- `tools/perf.ps1` measures startup time and memory per tab and adds a row to `docs/perf.md` (run before each release); `--perf-report=<file>` makes dsurf write its startup times.
- `tools/ui-shots.ps1` takes screenshots of the main screens of a debug build without touching the keyboard or mouse, for comparing releases.
- The selftest checks H.264/AAC playback and passkeys (WebAuthn), and names any step slower than 1.5 s.

### Fixed
- **Agent questions (dcode-ai) are shown.** When dcode-ai asked you to choose (e.g. "Which stack?"), the question never reached the panel and the agent waited forever. The panel now shows the question with its choices, a box for your own answer and its suggestion. Needs the matching dcode-ai update.
- **Shortcuts that sometimes did nothing.** When no page or panel had the keyboard (right after a pop-up, a closed tab or a click on the window edge), keys went to the bare window and were lost. They now run the shortcut and the page gets the keyboard back. Ctrl/Shift/Alt pressed quickly are no longer missed either.
- **Drag and drop files from Explorer.** Dropping files on a page works again (attachments in Gmail and Outlook, uploads, or the file opens in the tab). Files dropped on the sidebar open in new tabs.
- **Glass sidebar is see-through now.** In 0.0.7 the sidebar stayed solid (only a colour tint showed): the page under it painted an opaque background. Now the windows and desktop behind dsurf show through, blurred (Acrylic on Windows 11 22H2 and later, Mica on earlier Windows 11). Like other Windows apps, the glass turns solid while dsurf is not the active window.

## 0.0.7 (2026-12-10)

### New
- **Glass sidebar.** On Windows 11 the sidebar and the frame around the page are see-through Mica: the desktop shows through, blurred, under your space's colour tint. Turn it off in Settings › Layout › Glass sidebar for a solid sidebar. Windows 10 keeps the solid look.
- **Calendar in the sidebar.** Add your Outlook, Google or iCloud calendar by its ICS link (Ctrl+K › Calendar). Today's next meetings show above the Agents/Tasks/Notes buttons, with "now" and "in 10 min", and a **Join** button for Teams, Zoom, Meet and Webex meetings about to start. The Calendar page lists the next 30 days. Repeating meetings, cancelled and moved ones, and time zones (Outlook's included) are handled; calendars refresh every 15 minutes.

## 0.0.6 (2026-12-10)

### New
- **Extensions update themselves.** Once a day dsurf asks the Chrome Web Store for newer versions of the extensions you added from it and installs them quietly. Store extensions now keep their store ID, so their settings carry over when they update.
- **The store page knows what you have.** On an extension you added, the button reads "✓ In dsurf · Remove", and Google's "Remove from Chrome" removes it from dsurf.
- **Programs from new sites ask first.** A .exe, .msi or script from a site you have not used before waits for **Keep** or **Delete** (deleted after a minute with no answer). Sites you use save programs straight away.
- **Your tabs survive a crash.** If dsurf is closed by a crash, Task Manager or a power cut, its tabs come back next time, whatever the startup setting. Sessions are written safely, and dsurf falls back to the last good copy if one is damaged. Windows can reopen dsurf after an update restart.

### Changed
- **Zen's keymap.** Ctrl+S compact mode, Ctrl+Alt+S shows the sidebar, Alt+1…Alt+0 go to space 1…10, Ctrl+Alt+G/V/H/U split grid/vertical/horizontal/unsplit, Ctrl+Shift+K closes unpinned tabs, Ctrl+Shift+D pins, Ctrl+D bookmarks, Ctrl+O turns Glance into a tab, Alt+L little window, Alt+Shift+L Library. From Firefox: Ctrl+J downloads, Ctrl+Shift+P private window, Ctrl+Shift+B bookmarks bar. Boost moved to Ctrl+Alt+B; Save page has no key now. Shortcuts you changed yourself stay.
- Finished downloads leave the sidebar after a minute (the Library keeps them).

### Fixed
- The first key pressed after switching to dsurf (F5, Ctrl+R, Ctrl+Shift+R, any shortcut) was lost: the page gets the keyboard back once the window is in front.
- Program downloads (.exe, .msi…) no longer get cancelled. Chromium held them for a "Keep" choice dsurf never showed; the click is the choice now, and SmartScreen still checks the file.

## 0.0.5 (2026-12-10)

### Fixed
- The Chrome Web Store's own **Add to Chrome** button now installs the extension into dsurf (as does the **Add to dsurf** button). A message shows as soon as the download starts.
- **Extensions** is in the command bar (Ctrl+K) and the Start page search.
- The bookmarks strip at the top hides again once the pointer leaves it. Before, it could stay open.

## 0.0.4 (2026-12-10)

### New
- **New tab is a real tab**: Ctrl+T adds a "New tab" to the list showing the Start page, with the cursor already in its search field. What you open from there takes that tab's place.
- **Search on the Start page** suggests as you type, right under the field: open tabs (switch to them), bookmarks, history, dsurf places (Agent Center, Tasks, Notes, Library, Settings, Extensions…) and "Ask the agent". An empty field shows the sites you visited last. Arrow keys pick, Enter opens, Ctrl+Enter asks the agent.
- **Add to dsurf** button on Chrome Web Store extension pages (the store shows WebView2 only "Switch to Chrome").

### Fixed
- Ctrl+F puts the cursor in the find field so you can type at once.
- Failed downloads can be retried (or removed) from the sidebar.

## 0.0.3 (2026-12-10)

### New
- **Background updates** (installed Windows copy): dsurf looks for a new release a minute after it starts and every 6 hours, downloads the installer, checks it against GitHub's published SHA-256, and offers **Restart now**. If you do not restart, the update installs when you quit dsurf. Settings › About › "Update automatically" turns it off. Zip copies and builds from source never update themselves.

## 0.0.2 (2026-12-10)

### Fixed
- **Ctrl+F** opens the find field for the page instead of the address popup.
- **Ctrl+Shift+T** works for pinned tabs too: the page a pinned tab was reset from comes back as a tab. With nothing closed in this session, it reopens the most recent page from history that is not open.
- **Add to Chrome** on the Chrome Web Store installs the extension in dsurf (the package is checked the same way as a pasted link) instead of failing as a download.
- The window buttons showed twice (sidebar and bookmarks bar) over full-page views such as the Start page; only the bookmarks bar has them now.
- Start page: the widget dashboard is the default again (Calm stays a choice under Customize), and hiding a widget no longer leaves an empty column.

## 0.0.1 (2026-12-10)

First release of dsurf on the system web view. Version numbers start again at 0.0.1. The earlier Chromium-based builds (0.1.x) are retired.

### Architecture
- **New engine backend, `dsurf-engine-tauri`**: Tauri 2 with Microsoft Edge WebView2 on Windows and WebKitGTK on Linux. It replaces the embedded Chromium (CEF). The Windows download is a single 22 MB `dsurf.exe` plus the 0.5 MB MCP bridge; the engine is the WebView2 runtime that Windows keeps up to date.
- Same `Engine` trait and conformance suite as before. Browser logic, the tab model, Shields and the agent are unchanged.
- UI surfaces (sidebar, command bar, panels, split handles) are child web views on a private origin. Only dsurf's own views can reach the command endpoint, and no Tauri IPC is exposed.
- Early document scripts (ad-block scriptlets, Glance, Boosts) use WebView2's native document-created scripts, so they run before the page's own scripts.
- Release workflow builds `dsurf.exe`, the zip and the per-user installer on Windows, and a tar.gz and `.deb` for Linux (preview).

### New
- **Chrome extensions** (Windows): paste a Chrome Web Store link or extension ID in Settings › Extensions, or pick an unpacked extension folder. dsurf downloads the package from Google, checks its CRX3 signature and unpacks it; Microsoft Edge WebView2 runs it. Extensions can be switched off, removed and opened (options page); ones with a popup open from the puzzle button in the address row. Each profile keeps its own extensions; private windows run none.
- **Calm look** (adapted from Zephium, MPL-2.0): a graphite palette with no accent colour by default (Settings › Appearance can add one or follow the space colour), Browse / Work switch at the top of the sidebar, a space switcher in the header, and a quiet Start page: a dithered day or night sky with the time and three chips (trackers blocked, focus or time on the web, tasks due). The widget dashboard is one click away under Customize. New tabs open the Start page.
- **Agent Center** (sidebar menu, command bar, or the panel's "Open Agent Center"): one page for running, waiting, finished and scheduled agents. Start a task with an agent type (research, extract, compare, write, browse), a start page and an optional schedule. Running tasks can be paused, resumed and stopped; finished ones keep their answer, steps, model and duration (last 100, kept across restarts) and can be retried. Includes search, filters and the activity log.
- **Tasks v2** (its own page): lists with colours, priority, tags, notes, subtasks, repeating tasks (daily, weekdays, weekly, monthly, yearly), a week view, a change history per task, keyboard shortcuts and drag to reorder. The JSON format stays backward-compatible.
- **Notes v2** (its own page): folders (subfolders of the notes folder), tags from front matter or inline `#tags`, favourites, a formatting toolbar, live preview, and version history (a snapshot at most every 10 minutes, last 20 kept). Deleted notes go to a `.trash` folder. Notes stay plain Markdown files.
- **Model providers**: besides Claude and dcode-ai, the built-in agent runs on OpenAI, OpenRouter, Google Gemini, Ollama, LM Studio or any OpenAI-compatible server. Settings › AI Agent has the provider, key (one per provider, in the OS keychain), endpoint, a model list loaded from the provider, a connection test, and a model per agent type.
- **Start page**: backgrounds (five presets or your own picture, with a dim slider) and drag-to-reorder widgets.
- **Redesign** after a review of Zen, Arc, Dia, Comet, Vivaldi and Helium ([docs/ui-research.md](docs/ui-research.md)):
  - Sidebar: one header row with navigation and the window buttons; a labelled dock for Agents, Tasks, Notes and Library (with a running-agents badge); a profile button and the menu in the bottom row.
  - Command bar: quick actions when empty, "Ask the agent" for what you typed (`Ctrl+Enter`), grouped results with key chips.
  - Agent panel: shows the model in use; the setup card offers a key, dcode-ai or other providers.
  - Settings panes grouped (General, AI, Privacy and data, Advanced); Library empty states that say what goes there; a shorter tab menu with a More submenu; a compact shortcuts card.
  - Site panel (lock or shield button) floats over the tab list instead of pushing it down, with labelled actions; the Glance card shows the page on its own line; login cards show the site's icon.
  - Welcome tour: a step to set up the agent (an Anthropic key, dcode-ai, or later) and an overview of Agents, Tasks, Notes and Library.
  - Light mode checked on every page; on a dark Start page background, inputs and site tiles now match the glass cards.
- Settings › About shows the web view version.

### Fixed
- Settings, Library and the other dsurf page tabs opened empty: their data was only sent to the side panel.
- Filling a saved login could leave the fields empty when the dsurf window was not in front.
- The command bar no longer closes by itself when dsurf loses the foreground (another app, a locked screen) or while it is opening.
- A dsurf page tab (Settings, Library) that is asked to load a web address opens it in a normal tab instead.
- Dragging a split-view handle tracks the pointer on scaled (HiDPI) displays.
- Tracking parameters are stripped before a tab records the address.
- Cancel in the downloads list stops the download (WebView2 download operation).

### Known limitations
- Linux (WebKitGTK): shortcuts inside pages, popups as tabs, the custom context menu and the agent's page control are not wired up yet.
- Chrome extensions need Windows (WebView2) and do not run in private windows.
- No macOS build.
