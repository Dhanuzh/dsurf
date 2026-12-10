# UI research for the dsurf redesign (December 2026)

What current browsers do, and what dsurf takes from each. Sources are listed at the end.

## Findings

| Browser | What stands out | Take for dsurf | Leave |
|---|---|---|---|
| **Zen** (1.25b, Nov 2026) | Navigation, address and tabs live in one sidebar; compact mode hides it until the pointer reaches the edge; squircle shapes; its own branded settings page; "Little Zen" mini window; a "Clear tabs" button for unpinned tabs | One sidebar, no separate toolbar row; window controls and navigation in the same header; softer squircle radii; a "Clear" action on the tab list | Firefox-specific chrome |
| **Arc** | The command bar does everything; sidebar holds pinned, folders, spaces and the Library; media controls in the sidebar; double-click empty sidebar opens a new tab; Little Arc for quick lookups | Command bar as the hub, grouped and scannable; double-click empty sidebar for a new tab; media controls (dsurf has them) | Hiding the address entirely |
| **Dia** (Oct 2026 changelog) | Chat is a first-class surface scoped to the tab, a tab group or the profile; `@` mentions for tabs; hover previews on sidebar tabs | Agent panel shows its scope clearly (this page / background); assistant composer at the bottom with obvious context chips | A Chrome-like top toolbar |
| **Perplexity Comet** | Sidecar assistant (Alt+A) shows the agent's action trace; pause and stop always visible; asks permission before acting | Steps as a readable trace with status; pause/stop in reach; approval cards stay (dsurf already asks) | Background assistant behind a paywall |
| **Vivaldi 7** | Floating tabs, more depth in icons; a dashboard of widgets; command chains; panels on either side | Gentle depth (one shadow scale, raised surfaces); a widget start page (done) | Dense settings everywhere, many toolbars |
| **Helium** | Reduced padding, cleaner tab rendering, vertical tabs, few settings exposed | Tight rows (32 px), no decoration a row does not need | "Stripping is design" (reviewers find it bare) |
| **Brave** | Shields as a one-click site panel | Keep Shields in the address pill | — |

Ardia and Zephium have little current public material beyond what dsurf already matched in earlier work (icon picker, tab search, letter tiles).

## Decisions

1. **One sidebar, two header rows at most.** Row 1: brand, back, forward, reload, window controls. Row 2: the address pill with site actions. The separate toolbar row goes, which gives tabs 40 px more.
2. **Labelled quick access.** Agents, Tasks, Notes and Library sit as a row of labelled tiles under the address, not unlabelled icons at the bottom. The bottom bar keeps Settings, the space switcher, a profile button and New space.
3. **Profile and main menu** are real controls: the profile button shows the window's profile and switches it; the menu is the app menu (new window, private window, little window, import, settings, about).
4. **Extensions slot only when there is something in it.** Chrome extensions run on Windows (WebView2). The puzzle button in the address row appears once an extension is installed and lists them; an empty button would be a placeholder, which the brief rules out.
5. **Depth with restraint.** Three surface levels (sidebar, raised card, popover) with one shadow scale; glass (backdrop blur) only on popovers, menus and the command bar, never on content.
6. **Motion is short and functional.** 120 ms for hover and press, 200 ms for panels; nothing loops. `prefers-reduced-motion` turns transitions off.
7. **Every list has an empty state** that says what goes there and offers the one action that fills it.
8. **The command bar groups results** (Tabs, Commands, History, Bookmarks, Search) with headers, shortcut hints on the right, and a footer with the keys.
9. **The agent panel reads like Comet's trace:** a scope chip (this tab / background), steps as a timeline with status, and a composer with the model shown.

## Sources

- Zen Browser: [Wikipedia](https://en.wikipedia.org/wiki/Zen_Browser), [1.25b with Little Zen and dedicated settings](https://www.linuxcompatible.org/story/zen-browser-125b-arrives-with-little-zen-miniwindow-and-dedicated-settings/), [compact mode fixes](https://www.linuxcompatible.org/story/zen-browser-12111b-released-firefox-153-compact-mode-and-dragtomove-support/)
- Dia: [changelog](https://www.diabrowser.com/changelog), [Arc's greatest hits come to Dia](https://techcrunch.com/2025/11/03/dias-ai-browser-starts-adding-arcs-greatest-hits-to-its-feature-set), [2026 review](https://supasidebar.com/blog/dia-browser-mac-review-2026)
- Comet: [MIT AI Agent Index](https://aiagentindex.mit.edu/2025/comet), [multi-tab assistant](https://www.techradar.com/ai-platforms-assistants/gemini/perplexity-upgrades-comet-to-multitask-across-your-tabs), [launch](https://techcrunch.com/2025/07/09/perplexity-launches-comet-an-ai-powered-web-browser/)
- Vivaldi: [Vivaldi 7.0](https://vivaldi.com/blog/vivaldi-on-desktop-7-0/), [7.6 changelog](https://vivaldi.com/changelog-vivaldi-browser-7-6)
- Arc: [Little Arc](https://resources.arc.net/hc/en-us/articles/19235387524503-Little-Arc-Quick-Lookups-Instant-Triaging), [release notes](https://start.arc.net/release-notes), [Arc design guide](https://blakecrosley.com/guides/design/arc)
- Helium: [GitHub](https://github.com/imputnet/helium), [Techlore review](https://techlore.tech/helium-browser-review-a-truly-minimal-privacy-focused-chromium-browser/)
