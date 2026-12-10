# Changelog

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
