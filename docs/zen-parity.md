# Zen UI parity (2026-12-01)

Source: the user's installed Zen Browser (`C:\Program Files\Zen Browser\browser\omni.ja`),
inventoried and extracted read-only with the REA MCP server (13,611 entries).
Zen's own UI lives in `chrome/browser/content/browser/zen-components/*`,
`modules/zen/*`, `zen-styles/*`, its keyboard-shortcut module (45
`cmd_zen*` commands) and `defaults/preferences/firefox.js` (`zen.*` prefs).
dsurf reimplements **behaviour** clean-room; no Zen code or assets are copied.

| Zen feature (module / pref) | dsurf | Notes |
|---|---|---|
| Vertical tabs (`ZenVerticalTabsManager`) | ✅ | sidebar |
| Tabs on the right (`cmd_zenToggleTabsOnRight`) | ✅ | palette "Toggle sidebar side" |
| Essentials (`zen.tabs.essentials.max` 12) | ✅ | shared across spaces, grid |
| Pinned tabs + **reset to pinned URL** (`ZenPinnedTabManager`, `cmd_zenPinnedTabReset`) | ✅ | pinned URL recorded on pin; menu "Reset to pinned page" |
| Close on pinned = reset + unload + switch (`zen.pinned-tab-manager.close-shortcut-behavior`) | ✅ | |
| Folders (`ZenFolders`, `cmd_zenOpenFolderCreation`) | ✅ | collapsible, drag into, rename/delete; saved in session |
| Live folders (RSS/GitHub, `ZenLiveFolders*`) | ✅ | RSS/Atom feed folders, refreshed every 30 min (GitHub repo feeds work as Atom) |
| Tab renaming (`ZenTabRenamer`, `zen.tabs.rename-tabs`) | ✅ | double-click / F2 / menu |
| Spaces = workspaces (`ZenSpaceManager`): name, icon, own active tab | ✅ | |
| Space theme / gradient (`ZenGradientGenerator`, theme picker) | ✅ | colour wheel with up to 3 dots, harmonies (complementary/split/analogous/triadic/free), opacity, grain texture, auto/light/dark, presets; tints sidebar, panels and the window around the page |
| Space swipe gestures (`ZenSpacesSwipe`) | ✅ | two-finger horizontal swipe on the sidebar; Ctrl+Alt+←/→ |
| Unload space / others, close unpinned (`cmd_zenUnloadWorkspace`, `cmd_zenCloseUnpinnedTabs`) | ✅ | |
| Space routing (`ZenSpaceRouting*`) | ✅ | palette "Always open this site in this workspace"; new tabs for that site open there |
| Compact mode with hover reveal (`ZenCompactMode`, `zen.view.compact.*`) | ✅ | 12 px edge strip, verified live |
| Split view vertical / horizontal (`ZenViewSplitter`) | ✅ | Ctrl+Shift+S, palette; up to 4 panes |
| Split view grid (`cmd_zenSplitViewGrid`) | ✅ | 2×2 for 3–4 tabs; live views move between row panels (selftest checks the browsers survive) |
| Glance link preview (`ZenGlanceManager`, `zen.glance.activation-method` = alt) | ✅ | **Alt+click** → floating preview; Open as tab / Split / Close; Esc closes |
| Floating URL bar on type (`zen.urlbar.behavior` = floating-on-type) | ✅ | Ctrl+L / Ctrl+T / sidebar click |
| Domain-only URL in sidebar (`zen.urlbar.show-domain-only-in-sidebar`) | ✅ | |
| URL bar replaces new-tab page (`zen.urlbar.replace-newtab`) | ✅ | |
| Command palette / quick actions (`ZenUBActionsProvider`) | ✅ | `>` in the bar or Ctrl+K |
| Copy URL / as Markdown (`cmd_zenCopyCurrentURL*`) + toast (`ZenToasts`) | ✅ | Ctrl+Shift+C |
| Select recently used tab on close (`zen.tabs.select-recently-used-on-close`) | ✅ | |
| Close tab on Back with no history (`zen.tabs.close-on-back-with-no-history`) | ✅ | link-opened tabs return to opener |
| Media controls (`ZenMediaController`) | ✅ | card for playing background tabs, play/pause, mute; 🔊 on tabs |
| Boosts / Zap element hide (`ZenBoostsManager`, `ZenZapOverlayChild`) | ✅ | per-site editor (Ctrl+Shift+B): colour tint wheel, brightness/saturation/contrast, smart-invert dark mode, font, size, case, Zap, custom CSS, shuffle/reset/delete; applied before page scripts on every load |
| Mods (CSS themes, `ZenMods`) | ✅ | Settings › Mods: built-in gallery (10), your own CSS mods (create/edit/remove), enable/disable all, import/export JSON, live reload; `<profile>/chrome/dsurf.css` still works. Zen's online store targets Firefox, so it is not offered |
| Window drag on sidebar (`ZenWindowDrag*`) | ✅ | frameless window, own buttons |
| Download animation (`ZenDownloadAnimation`) | ✅ | a dot arcs into the downloads list (Settings toggle) |
| Library (`library-*`: history, downloads, boosts) | ✅ | full-page Library (Ctrl+Shift+O): history by day with search, delete and clear ranges (hour…everything), downloads, boosts, recently closed |
| Share (`ZenShare*`) | ✅ | dsurf's own share sheet on every OS (address-bar button, tab menu, palette): QR code, copy link / Markdown, e-mail, X, Bluesky, Reddit, LinkedIn, WhatsApp, Telegram; on Windows also "More…" opens the system share sheet (DataTransferManager) |
| Welcome / onboarding (`ZenWelcome`) | ✅ | first-run tour filling the window: search engine, Essentials picker, Shields, space colour, shortcuts |
| Settings panes (`zen-settings`, preferences) | ✅ | full-page Settings (Ctrl+,) with search: Look and Feel (theme, dark style Default/Night/Colorful, sidebar width/side, text size, new-tab button, domain-only, compact), Tab Management (recent-on-close, close-on-back, 6 pinned-close behaviours, restore pinned on start, Ctrl+Tab by recent use, sleep timer), Spaces, Profiles, Glance (trigger key), Search (8 engines + custom), Startup & Downloads, Privacy & Shields (per-site modes, clear history ranges, clear on exit), Mods, Keyboard Shortcuts (rebind/reset), AI Agent, About |
| Profiles (`ProfilesParent`, space "Set Profile") | ✅ | profiles = separate cookie jars in one process; any space can use one (tabs reopen in it keeping history); each profile also keeps its own browsing history and bookmarks; cookie and history isolation verified in the selftest |
| Bookmarks | ✅ | star in the address bar / Ctrl+Shift+D; Library › Bookmarks (folders, search, delete); address-bar suggestions; per profile |
| Import from other browsers (`migration`) | ✅ | Settings › Import Data and a welcome-tour step: bookmarks, history (6 months) and pinned sites from Chrome, Edge, Brave, Vivaldi, Opera/GX, Chromium, Helium, Arc, Dia, Comet, Firefox, Zen, Floorp, LibreWolf, Waterfox, Safari (reader adapted from Zephium's MPL-2.0 `zephium-import`). Passwords and cookies are never read |
| Icons and type | ✅ | Phosphor icon set (MIT) everywhere instead of emoji, Inter variable font (OFL), icon picker for spaces and profiles |
| Motion | ✅ | tabs animate in/out, space switch slides, folders collapse smoothly, popovers/menus/toasts spring in; keyed rendering so state pushes touch only changed rows; honours reduced motion |
| Private windows | ✅ | Ctrl+Shift+N or the ⋯ menu: throwaway profile, no history or session, dark styling; data gone when the last one closes |
| Open tab in another profile (Zen "container tab") | ✅ | tab menu › Open in profile / Open in private window |
| Print, Save page as | ✅ | Ctrl+P; Ctrl+S saves a single-file .mhtml into Downloads |
| Reader view | ✅ | Ctrl+Alt+R or ⋯ menu; Mozilla Readability (Apache-2.0) in an overlay on the page, text size, Esc closes |
| Cookie-banner blocking | ✅ | EasyList Cookie, Brave cookie notices and uBlock cookie-notice lists on by default |
| Tab auto-archive (Arc) | ✅ | Settings › Tab Management: close regular tabs not seen for 12 h … 30 days (off by default); they stay in Recently closed |
| Automatic picture-in-picture | ✅ | a playing video floats when you leave its tab and returns when you come back (Settings toggle) |
| Work canvas (Zephium) | ✅ | Ctrl+Shift+J: goal → up to 3 parallel helpers in a hidden agent window ("Watch" shows it), pages and steps on a pannable canvas, written-up answer and next steps; next steps → Tasks; "Continue in Work" from the agent panel |
| Notes, Tasks, Focus & time (Zephium) | ✅ | Ctrl+Alt+N panel: Markdown notes in Documents/dsurf Notes; tasks with natural dates ("call Anna tomorrow 3pm") and due reminders; focus rounds that pause chosen sites; time per site (on this device, 30 days) |
| Start page (Zephium) | ✅ | new tab opens clock, search, top sites, today's tasks, focus and recent Work (Settings toggle) |
| Desktop launcher | ✅ (Windows) | Ctrl+Shift+Space anywhere opens dsurf's command bar; no portable global hotkey on Linux |
| Drag a tab onto the page to split (Ardia/Zen) | ✅ | dropping a sidebar tab on the page adds it as a split pane |
| Default browser | ✅ | Settings › About: registers dsurf (HKCU on Windows, .desktop + xdg-settings on Linux) and opens the OS default-apps page; links from other apps open as tabs in the running dsurf |
| Updates | 🟡 | "Check for updates" asks GitHub's latest release once a release channel is set (`DSURF_RELEASES_API`); dsurf has no public release page yet, and installing stays manual |
| Custom keyboard shortcuts (`pane-zen-CKS`) | ✅ | click to record, conflicts refused, reset one/all |
| Sync spaces across windows (`ZenWindowSync`) | ✅ | new windows get the same spaces; new/renamed/recoloured spaces propagate (tabs stay per window) |

Verified live on Windows (screenshots + simulated input): floating bar,
typing and filtering, palette → rename via the bar's input mode, Glance via
Alt+click, Esc closing Glance, compact hover reveal, frameless drag regions.
Everything above marked ✅ is also exercised by `dsurf --selftest` in
Chromium (Linux, and Windows with the sandbox on), except media playback
(no audio in CI; mute is tested).

Findings while building: CEF overlays are opaque (the bar resizes itself to
its card); an overlay only reliably takes focus after its first show, so the
bar is pre-shown at 1×1 px at startup; JS `prompt()` is unavailable in
dsurf's views, so text input uses the bar's "ask" mode.
