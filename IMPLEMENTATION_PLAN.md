# dsurf implementation plan

_Status as of 0.0.1 plus unreleased work (December 2026). This plan replaces the earlier plan (v3, Chromium/CEF), which is no longer in the repository._

## Architecture decisions

| # | Decision | Why |
|---|---|---|
| 1 | **Engine: the system web view through Tauri 2** (WebView2 on Windows, WebKitGTK on Linux), replacing an embedded Chromium (CEF). | A 22 MB download instead of hundreds of MB. Windows keeps the engine patched, so there is no Chromium security backlog to carry. WebView2 is Chromium, so DevTools-protocol features (agent snapshot, trusted input, Shields scriptlets) keep working. |
| 2 | **`Engine` trait stays the only boundary** (`crates/dsurf-engine`). The new backend `dsurf-engine-tauri` passes the same conformance suite as the old one. | The browser logic, tab model, agent and Shields did not change for the port. A future backend (for example WKWebView on macOS) needs only this trait. |
| 3 | **One frameless native window per dsurf window, one child web view per tab and per UI surface** (sidebar, command bar, dock, top bar, split handles). | Pages and UI run in separate processes and origins. The UI is never exposed to page scripts. |
| 4 | **UI is plain HTML/CSS/JS on a private scheme** (`https://dsurf.localhost` on Windows, `dsurf://localhost` on Linux). Only dsurf's own views may call `/api`, and other web views get 403. No Tauri IPC is exposed to any view. | Small, fast, no front-end build step. The single command endpoint is easy to audit. |
| 5 | **WebView2 hooks**: `WebResourceRequested` (Shields, test hosts), `NavigationStarting` (tracking-parameter stripping, early scripts), `NewWindowRequested` (popups, Glance, page messages), `AcceleratorKeyPressed` (shortcuts), custom context menu items, `CallDevToolsProtocolMethod` (agent). | Parity with the CEF build without patching the engine. |
| 6 | **Early document scripts use `AddScriptToExecuteOnDocumentCreated`.** They are registered before engine-started navigations. A changed script on a new in-page navigation cancels it and loads again 30 ms later. | Scriptlets and the Glance hook must run before page scripts. The DevTools `addScriptToEvaluateOnNewDocument` route raced with fast pages. |
| 7 | **Local-first data**: notes are Markdown files, tasks and history are JSON in the profile, and secrets are in the OS credential store. | Works offline and with AI off. The user owns the files. |
| 8 | **AI is optional and consented**: bring your own key (Claude, OpenAI, OpenRouter, Gemini), a local model (Ollama, LM Studio, any OpenAI-compatible server), or dcode-ai over ACP. Non-Claude providers go through one adapter that translates the Messages API shapes to chat completions, so the agent loop is provider-independent. Page text goes to a model only when the user asks the agent. It is wrapped as untrusted data, and risky actions need approval. | Privacy and safety. The browser is fully usable with AI disabled. |

## Status by area

Legend: ✅ shipped and covered by `dsurf --selftest` on WebView2 · 🟡 shipped, partial · ⬜ not started.

### Browser shell
- ✅ Vertical tabs, Essentials, pinned tabs, folders (icons, live RSS folders), tab search, drag-and-drop, rename, duplicate cleanup, "tidy up", archive of old tabs
- ✅ Spaces with colours, themes, icons and per-space profiles; space routing rules
- ✅ Split view (2–4 panes, drag-to-split, resizable, grid, stacked), Glance previews, little windows, private windows
- ✅ Command bar (`Ctrl+K`) over tabs, history, bookmarks, commands; desktop launcher (`Ctrl+Shift+Space`, Windows)
- ✅ Session restore (window layout, spaces, splits), reopen closed tab, tab sleep after 30 minutes idle (never earlier)
- ✅ Shields: network blocking, cosmetic filters, uBO scriptlets, tracking-parameter stripping, zap, per-site modes
- ✅ Downloads, PDF viewer, reader view, save page, screenshot, print, find, zoom, mute, share sheet
- ✅ Bookmarks bar, library, history (per profile), import from 16 browsers
- 🟡 Linux (WebKitGTK): browsing works; page shortcuts, popups as tabs, the context menu and the agent's DevTools control are Windows-only for now
- ⬜ macOS (needs a WKWebView backend)
- ⬜ Extensions (WebView2 supports some; not wired up)

### New tab / start page
- ✅ 0.0.1 redesign: greeting, date, time and space; search; quick actions (agent, research, note, tasks); frequent sites; widgets Today, Notes (with quick note), Recent, Focus & Work; hide and reorder widgets
- ✅ Backgrounds (presets or your own picture, dim slider); drag-to-reorder widgets

### Productivity
- ✅ Tasks with natural-language dates ("send report at 4pm"), due reminders, task from page, focus rounds that pause chosen sites, time per site
- ✅ Notes as Markdown files, note from page, search, open folder
- ✅ Work canvas: describe an outcome; parallel helpers browse and write up the answer, which persists
- ✅ Tasks page: lists, priority, tags, notes, subtasks, repeating tasks, week view, per-task history, keyboard and drag reorder
- ✅ Notes page: folders, tags (front matter and inline), favourites, formatting toolbar, preview, version history, trash

### AI and agents
- ✅ Agent panel (`Ctrl+Shift+E`): Ask (read-only) and Do (acts with approvals); trusted click/type with hit testing; approval cards for leaving sites, risky clicks and personal data; password fields never typed
- ✅ Background tasks, schedules, inbox, action cache (replays without model calls)
- ✅ Prompt-injection suite: 50/50 blocked against an obedient model (`dsurf-agent::evals`)
- ✅ dcode-ai integration both ways: dcode-ai drives dsurf over the owner-only control socket (doorbell approval, page-level DevTools only), and the agent panel can run on `dcode-ai acp`
- ✅ MCP: `dsurf-mcp` bridge for outside agents (isolated agent window); outside MCP servers' tools offered to the agent, each call approved
- ✅ Providers: Anthropic, OpenAI, OpenRouter, Gemini, Ollama, LM Studio, custom OpenAI-compatible, and dcode-ai; keys per provider in the OS keychain; model list, connection test, model per agent type. The selftest runs a background task against a local fake OpenAI-compatible server
- ✅ Agent Center: running, waiting, finished and scheduled agents on one page; pause, resume, stop, retry; persistent history with answer, steps, model and duration; agent types; activity log

### Settings and personalisation
- ✅ Look and Feel (mode, dark style, accent, font size, sidebar side and width, compact), spaces, search engines (custom), privacy (clear on exit), shortcuts (every one rebindable), downloads, mods (user CSS), boosts, import, profiles, sync (encrypted folder), default browser, updates

## Remaining work, in order

1. **Linux parity on WebKitGTK**: key handling, popups and the context menu through `webkit2gtk`, then the agent's page control through WebKit's inspector protocol or an injected bridge.
2. **Streaming replies** from providers in the agent panel (today a reply appears when it is complete).
3. **Settings search and grouping** polish for the growing number of panes.
4. **macOS** backend (WKWebView) behind the same `Engine` trait.

Done since 0.0.1: Agent Center, Tasks v2, Notes v2, direct providers with a model per agent type, start page backgrounds and drag reorder.

## Testing

- `cargo test`: unit tests for the portable crates (tabs model, omnibox, history, Shields, agent safety and evals, MCP, importers).
- `cargo clippy --all-targets -D warnings` on Linux and Windows.
- `dsurf --selftest` (Windows, WebView2): the engine conformance suite (navigation, history, lifecycle, profiles, DevTools), Shields, then about 60 UI journeys driven through the real sidebar, command bar and pages. CI runs it on every push. It passed 4 of 4 runs back to back before 0.0.1.
