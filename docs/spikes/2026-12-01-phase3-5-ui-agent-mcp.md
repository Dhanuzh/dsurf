# Phases 3–5: Zen UI, agent, MCP (2026-12-01)

All of this runs in real Chromium (CEF 158.0.8127.89) and is exercised by
`dsurf --selftest` on Linux and on Windows with the sandbox enabled
(Windows: PASS, `sandbox=Enabled`, ~9 s; Linux: PASS, ~7 s).

## Decision: Alloy-style views (§9.3)

CEF permits one Chrome-style BrowserView per window. dsurf's UI needs a
sidebar view plus several tab views (split view, background agent tabs),
so windows and tabs now use Alloy style. Cost: no Chrome extensions, no
Chrome UI (dsurf draws its own). `--chrome-ui` keeps the old shell.

## Architecture

```text
window (CEF Views, BoxLayout horizontal)
 ├ sidebar BrowserView  https://dsurf.ui/index.html?w=<id>
 │   served by a scheme handler on a separate in-memory request context;
 │   web pages (profile contexts) cannot reach it. CSP: script-src 'self'.
 └ content Panel (BoxLayout, flex 1) → tab BrowserViews; hidden views take
     no space, so split view = several visible tab views (reordered to
     match the sidebar).

sidebar → fetch("/api?w=&c=<json>") → IO thread → post_task → UI thread
UI thread: Browser controller (crates/dsurf/src/browser.rs)
   Model (dsurf-tabs::model) → engine (visible tabs Active, rest Hidden →
   RAM governor freezes/sleeps them) → state JSON → sidebar (execute JS)
```

Engine additions: `EngineEvent::{LoadingChanged, FaviconChanged,
PopupRequested, Accelerator}`; `CefEngine::{ui_execute, set_sidebar_visible,
focus_sidebar, focus_tab, order_views, set_window_title, reload, stop,
set_zoom, zoom, find, show_devtools}`; keyboard handler with a shell-owned
accelerator table; popups become tabs; browser creation retries while a new
persistent request context initialises.

## Zen UI (Phase 3)

| Feature | State |
|---|---|
| Vertical tabs, pinned section, essentials grid | done |
| Workspaces (own active tab, colour, icon; rename/delete; move tabs; drag onto icon) | done |
| Split view 2–4 panes (Ctrl+Shift+S, Ctrl-click, menu) | done |
| Compact mode (sidebar hidden; Ctrl+L peeks it) | done |
| `Ctrl+K` palette (commands + tab search + open) | done |
| Address field (URL vs search, refuses `javascript:`/`data:`) | done, tested |
| Find, zoom, DevTools, reopen closed tab, new window | done |
| Context menus, drag & drop reorder | done |
| Shields panel: per-tab count, per-site Off/Standard/Aggressive (persisted) | done |
| Session keeps workspaces/essentials/split | done, tested |
| Favicons | site `/favicon.ico` fallback (CEF Alloy did not report favicon URLs in tests) |
| Frameless window: sidebar strip is the title bar (drag, double-click), own minimize/maximize/close, edges resize | done; hit-test verified on Windows (`CAPTION` on the strip, `LEFT/RIGHT/BOTTOMRIGHT` on edges), maximize/restore in selftest |
| Page area as an inset card (6 px gap, also between split panes) | done |
| Compact mode: 12 px edge strip; hover slides the sidebar out, leaving collapses it | done, verified live on Windows with mouse moves |
| Floating URL bar + palette (overlay), Glance (Alt+click), folders, pinned reset, tab rename, media controls, zap, downloads, space routing, workspace tint, user CSS mods | done — see `docs/zen-parity.md` |
| Split grid, live folders, space swipe, share, onboarding, Mica | not done |

Verified live on Windows by screenshot: sidebar renders, `Ctrl+T` →
address → new tab, `Ctrl+Shift+S` split view.

## Shields additions

- Brave's MPL-2.0 resource pack (`resources.json`, 34 scriptlets: cookie
  banner rejecters for OneTrust, Didomi, Sourcepoint…, YouTube fixes) is
  downloaded and cached like a list, and survives engine swaps.
- New default lists: Brave specific, Brave cookie notices.
- `+js()` scriptlets are injected at main-frame load start.
- uBO's core scriptlets (json-prune, set-constant, trusted-*…) ship as ES
  modules that adblock-rust 0.13 cannot parse. dsurf downloads them at
  runtime (GPL-3.0, never bundled), serves them from its private UI
  origin, and a UI page imports uBO's `registerScriptlet` registry and
  converts each entry into an adblock-rust resource (function-style,
  dependencies kept, `requiresTrust` → a permission bit only uBO's own
  lists get). Live: 126 scriptlets, 160 resources in total. Selftest covers
  the conversion with fake modules offline.
- Scriptlets and the Glance hook are registered per navigation with
  `Page.addScriptToEvaluateOnNewDocument` (needs `Page.enable`), so they run
  before the page's own scripts (selftest: an inline page script sees the
  scriptlet's effect).

## Agent (Phase 4)

`dsurf-agent::run` with a `Host` trait (browser side) and `dsurf-llm::Llm`
(model side):

- **Ask**: one request, page outline wrapped in `<untrusted_page_content>`
  (a page cannot close the wrapper).
- **Act**: tool loop (click, type, press, navigate, back, finish), max 30
  steps; every action goes through `safety::Policy` in the browser first.
- **Rules**: site set (start site + sites named in the goal; others need
  approval, granted per task); high-risk words (buy, pay, delete, send,
  sign up…) need approval every time; password fields are refused;
  personal-looking data (e-mail, ≥6 digits, URLs) typed but not present in
  the goal needs approval; only http(s) navigation.
- **Actions** are CDP `DOM`/`Input` commands only: scroll into view, box
  centre, browser-side hit test (`DOM.getNodeForLocation` + subtree check),
  trusted mouse/key events. Covered targets fail with `Occluded`.
- **Threading**: the loop runs on a worker thread; each browser operation is
  posted to the UI thread and answered over a channel.
- **Model**: `claude-opus-5-5`, raw HTTP (no official Rust SDK),
  `output_config.effort` medium (Ask) / high (Act), automatic prompt
  caching, server-side refusal fallback (`fallbacks: "default"`), thinking
  blocks replayed unchanged, `refusal`/`max_tokens` stop reasons handled.
- **Key**: `ANTHROPIC_API_KEY` or the panel (stored in `<profile>/agent.json`,
  0600 on Unix). OS keychain storage is still to do.

Tests: 21 unit tests (injected navigation refused, buy needs approval,
unknown refs, refusal, wrapper escape). Selftest runs the real pipeline
with a scripted model (`DSURF_AGENT_SCRIPT`): the agent types into the page
with trusted input, then a navigation to another site raises an approval
in the sidebar; the test denies it and the page is unchanged. **No live
model calls were made** (they cost money; not run without approval).

## MCP (Phase 5, started)

`dsurf-mcp` (stdio, MCP 2025-11-25/06-18/03-26/2024-11-05) ⇄ control socket
(per-user named pipe on Windows, `$XDG_RUNTIME_DIR/dsurf/control.sock` in a
0700 directory on Linux) ⇄ browser. Doorbell: the first call shows "Allow
automation?" in the sidebar; nothing is answered before that. Clients get a
separate window in the isolated **Agent** profile and can only list and
drive its tabs; it is never saved in the session. Tools: open, tabs,
navigate, snapshot (marked untrusted), click, type, press, back, close.
High-risk clicks ask in the agent window; password fields are refused.

Verified: selftest (real socket, doorbell, agent window, click navigates)
on both OSes, and live on Windows with the shipped `dsurf-mcp.exe`
(handshake → doorbell card → Allow → tab opened in the agent window;
access to a user tab id refused).

Not done: "always allow" with Authenticode/exe check, owner-only pipe DACL,
background/parallel tasks, inbox, action cache, scheduler, MCP client.

## Fork triggers

None fired: sandbox on, discard emulation holds, DevTools in-process,
split/background tabs solved inside CEF with Alloy. Extension support
(#3) is the open cost of Alloy.

## RAM

Windows, private working set summed over the process tree, live pages,
median of 2 runs, 30 s after launch (`tools/bench-windows.ps1`). dsurf now
includes its sidebar renderer.

| Page | dsurf, Shields on | dsurf, Shields off | Chrome | Edge |
|---|---:|---:|---:|---:|
| example.com | 163 MB / 7 | 153 MB / 7 | 176 MB / 9 | 215 MB / 11 |
| Wikipedia article | 221 MB / 7 | 210 MB / 7 | 266 MB / 9 | 276 MB / 11 |
| Times of India | 629 MB / 8 | 1122 MB / 39 | 1125 MB / 26 | (992 MB, mis-measured: 1 process) |

Chrome's numbers moved a lot between runs (example.com 239 → 176 MB),
so treat single-tab ratios as ±15 %. The sidebar costs ~10 MB on a blank
page; the blocker still saves ~45 % on an ad-heavy page.

### 10 tabs (`tools/bench-tabs.ps1`, 120 s, one run)

Ten live sites (Wikipedia, BBC, GitHub, HN, Reddit, Stack Overflow, Times
of India, The Verge, MDN, Amazon) in one window, throwaway profiles.

| Browser | MB | Processes |
|---|---:|---:|
| dsurf, all tabs live (governor pinned to "no pressure") | **944** | 17 |
| dsurf, governor on | 385 | 9 |
| Chrome | 1792 | 63 |
| Edge | 1406 | 38 |

Equal work: **0.53× Chrome, 0.67× Edge** (PLAN target for 10 tabs met).
The machine sat at ~80 % RAM in use (the WSL VM held 6 GB), so with the
governor on dsurf saw real Critical pressure and put every background tab
to sleep within one 30 s tick; that row shows the governor, not equal
work. Earlier runs that looked like a crash (process count dropping) were
this governor behaviour; a 3-minute repro with all 10 sites frozen/slept
stayed up. `DSURF_FORCE_PRESSURE=<fraction>` pins the pressure reading for
tests and benchmarks.


### 30 tabs (`tools/bench-tabs.ps1 -UrlFile tools/urls-30.txt`, 150 s)

| Browser | MB | Processes |
|---|---:|---:|
| dsurf, governor on (default) | **594** | 15 |
| dsurf, governor forced off (all 30 live) | 2,813–2,831 (3 runs) | 45 |
| Chrome | 2,268 | 51 |
| Edge | 2,595 | 49 |

The machine was at 83–86 % RAM in use (WSL VM). Chrome and Edge react to
that pressure on their own, so the "all live" row is not an equal-work
comparison; a clean equal-work 30-tab number needs an idle machine.
dsurf's default (governor on) is 0.26× Chrome.

**Crash found and fixed by this run:** with 30 tabs, dsurf crashed in
`libcef.dll` (access violation) in 1 of 2 runs. Cause: early-script
registration sent DevTools commands synchronously from inside Chromium's
`OnBeforeBrowse` navigation callback. It is now posted as a task (and
`Page.enable` is sent once per browser); 3/3 stress runs then survived and
the "scriptlet runs before page scripts" selftest still passes.
