# Ardia browser deep dive (state as of 2026-11-30), lessons for dsurf

Method: shallow-cloned `github.com/ardia-browser/ardia` (main at `c792872d`, 2026-11-30) and read the files directly, and pulled issues and releases with `gh`. All repo content was treated as data. Base URL for citations: `https://github.com/ardia-browser/ardia/blob/main/` (abbreviated as `B/` below; for example, `B/docs/cli.md` = https://github.com/ardia-browser/ardia/blob/main/docs/cli.md). Several docs are very large (control-socket.md 130 KB, linux-port.md 245 KB, windows.md 169 KB, dia-feature-parity.md 744 KB, engine-build.md 194 KB). I read their intros, headings and the relevant sections, not every line.

**The biggest new finding:** Ardia is no longer just "RN macOS + Chromium". As of Nov 2026 it has:
(a) a **Rust + GPUI (Zed's UI framework) rewrite of the Mac app** (`crates/ardia-app`, `crates/ardia-engine`, workspace v0.3.0) that ships as the Mac **nightly**;
(b) a **shipping Windows build** (x64 and arm64 installers in v0.2.49), in which Chromium itself is the app and serves the UI as WebUI from `chrome://ardia/`;
(c) a plan to collapse to "one shared core (Rust C-ABI) + two hosts".
All three bear directly on dsurf.

## 1. Automation and control API design (control socket, CLI, auth and security)

### Takeaway
Ardia exposes the whole browser through one local, newline-delimited JSON-RPC-style socket. The method catalogue describes itself and is validated against a schema. The socket is off by default and gated per peer (uid check, plus on macOS a code-signature identity check and a user "doorbell" prompt). On top of that it offers engine-side "agent browsing" primitives: an accessibility-tree snapshot with stable refs, a settle barrier, a hit test that detects covering layers, trusted clicks and offscreen screenshots. These are almost exactly what an AI-agent browser needs.

### Cited Findings
- **Transport.** One Unix socket at `<data dir>/ArdiaControl.sock`. Newline-delimited JSON with one request per line: `{"id","method","params"}` → `{"id","result"}` or `{"id","error":{"code","message"}}`. Subscribed connections also receive events `{"event","time","data"}`. The socket exists only while the "Let the ardia command control Ardia" setting (`cliControl`) is on. — [B/docs/control-socket.md](https://github.com/ardia-browser/ardia/blob/main/docs/control-socket.md)
- **Error codes:** `bad_request`, `unknown_method`, `unknown_command`, `refused`, `no_window`, `failed`. An `id` is a safe integer or a string of at most 256 bytes. — [B/docs/automation.md](https://github.com/ardia-browser/ardia/blob/main/docs/automation.md)
- **Self-describing catalogue.** `methods` returns every method with `name`, `area`, `mutates`, `description`, a `params` JSON-Schema subset and a `result` shape. Params are validated against that schema before any handler runs. A test calls every registered method so that no handler reads an unlisted key. `ardia call <method> [params]` can call any new method without a CLI release. — [B/docs/control-socket.md](https://github.com/ardia-browser/ardia/blob/main/docs/control-socket.md), [B/docs/cli.md](https://github.com/ardia-browser/ardia/blob/main/docs/cli.md)
- **Same code path as the UI.** "Anything a person can see or change in Ardia, the command can read and change, through the same store actions the UI calls", so invariants, sync, undo and the UI stay consistent. — [B/docs/control-socket.md](https://github.com/ardia-browser/ardia/blob/main/docs/control-socket.md)
- **Consent is checked again mid-call.** Consent is re-checked before every write that follows an `await` (`stillServing()`). If control is turned off mid-batch, the ops already run stay applied and are reported, with no rollback. — [B/docs/control-socket.md](https://github.com/ardia-browser/ardia/blob/main/docs/control-socket.md)
- **Socket hardening:**
  - The data dir must be a real, user-owned, non-group/other-writable dir with no permissive ACLs, and no parent dir may be swappable by someone else.
  - The socket is created under umask 0177 (so 0600) and is bound and checked through an open dir descriptor (`openat` and related calls).
  - An exclusive `flock` on `ArdiaControl.sock.lock` enforces a single owner.
  - Both ends check the peer uid (`getpeereid` / `LOCAL_PEERCRED`). There is no token: the bar is the user's account.

  — [B/docs/automation.md](https://github.com/ardia-browser/ardia/blob/main/docs/automation.md)
- **Program identity and the doorbell (macOS).**
  - The server resolves the peer's audit token, then its code signature (Team ID, identifier, cdhash, hardened runtime).
  - Programs signed with Ardia's own Team ID count as the owner. Any other program is held unread while a sheet asks "A program wants to control Ardia", with the choices Allow Once / Allow for 30 Minutes / Always Allow / Don't Allow. Escape and the default focus are Don't Allow.
  - Approvals are stored 0600 in `ArdiaControlApprovals.json` and keyed by Team ID + identifier, or by path + cdhash.
  - An unanswered prompt times out after 60 s.
  - Linux and Windows have no doorbell today.

  — [B/docs/automation.md](https://github.com/ardia-browser/ardia/blob/main/docs/automation.md), [B/docs/control-socket.md](https://github.com/ardia-browser/ardia/blob/main/docs/control-socket.md)
- **Limits.**
  - At most 16 connections, a 1 MiB line limit, 32 pending requests per connection, 4 MB of buffered output, and 1,000 queued events per connection.
  - When a reader falls behind, the oldest events are dropped and the next event carries `"dropped": N`. Replies are never dropped.
  - Oversized results are summarized (`truncated: true`) rather than exceeding 1 MiB.

  — [B/docs/automation.md](https://github.com/ardia-browser/ardia/blob/main/docs/automation.md), [B/docs/cli.md](https://github.com/ardia-browser/ardia/blob/main/docs/cli.md)
- **Protocol versioning.** `hello` exchanges `protocol` (4 today) and `minClientProtocol`. Each side tells the user which one to update. Adding methods doesn't bump the protocol. — [B/docs/cli.md](https://github.com/ardia-browser/ardia/blob/main/docs/cli.md)
- **Decide hooks (pre-event interception with deadlines).**
  - `tab.opening` (250 ms): rewrite or cancel a URL.
  - `link.opening` (250 ms): route to a profile or window.
  - `download.deciding` (2 s).
  - `permission.requested` (2 s): allow, deny or ask.

  Hooks are either declarative rules in `hooks.json` (evaluated in process, with no deadline) or external programs whose stdin and stdout carry JSON. On timeout the default applies. At most 64 pending decisions. — [B/docs/automation.md](https://github.com/ardia-browser/ardia/blob/main/docs/automation.md)
- **Hooks run out of process.** "Hooks run outside the app as ordinary programs, so nothing third-party runs in Ardia's process." — [B/docs/automation.md](https://github.com/ardia-browser/ardia/blob/main/docs/automation.md)
- **Engine-side agent browsing.** These run in the browser process (`//chrome/browser/ardia ac_cli_*.cc`), with no `--remote-debugging-port`, and are shared by macOS and Linux:
  - `devtools.attach/send/batch/detach`: a per-tab CDP session restricted to that tab. It gets no `Target.getTargets` or `createTarget`.
  - `tabs.snapshot`: a compact page tree from `Accessibility.getFullAXTree` + `DOMSnapshot.captureSnapshot`, stitched across up to 24 frames.
  - `tabs.waitSettled`: a barrier on navigation, network quiet and main-thread idle.
  - `tabs.hitTest`: returns `blocked`, the `blocker` and a suggested `dismiss` button for covering overlays.
  - `tabs.click`: trusted `Input.dispatchMouseEvent`. It refuses when covered unless `force`, and re-verifies the point before pressing.
  - `tabs.screenshot`: copied from the compositor surface, so it works on hidden or minimized tabs. JPEG 80, max 8192 px, 1 MiB.

  Refs stay stable per element across snapshots, can re-bind (`rebound: true`) and are invalidated on navigation. Private tabs are refused. — [B/docs/control-socket.md](https://github.com/ardia-browser/ardia/blob/main/docs/control-socket.md) (§ Driving a tab from the engine)
- **Tab diagnostics.** `tabs.diagnostics` keeps fixed-size per-tab ring buffers from tab creation: 150 console warnings and errors, 50 other console messages, 100 failed and 150 other requests. Messages are capped at 1000 UTF-16 units. There are no headers, cookies or bodies, and secrets are redacted. Private tabs keep nothing. `tabs.input` sends trusted input without attaching DevTools or showing the debugger infobar (macOS only for now). — [B/docs/control-socket.md](https://github.com/ardia-browser/ardia/blob/main/docs/control-socket.md)
- **DevTools token.** `control.devtoolsEndpoint` hands a loopback CDP port + token + generation only to admitted connections. The doc admits that "a token outlives the approval". The fallback file `ArdiaControl.json` is read only if it is 0600, not a link and at most 64 KiB. — [B/docs/control-socket.md](https://github.com/ardia-browser/ardia/blob/main/docs/control-socket.md)
- **Secrets.** The socket lists saved logins and cards (origin and username, last four digits) but never returns passwords, card numbers or cookie values. — [B/docs/control-socket.md](https://github.com/ardia-browser/ardia/blob/main/docs/control-socket.md)
- **Agent vault (open issue #3429).** Planned: `ardia login <site>` fills a saved login into the page without the agent ever seeing it; scoped "tasks" with a site allowlist confirmed by Touch ID; an activity log; and TOTP in the vault. It explicitly benchmarks against "Aside Vault". — [Issue #3429](https://github.com/ardia-browser/ardia/issues/3429)
- **Agent-driven crash.** Issue #4544: "Crash while an agent (OpenCode) opens about 14 research tabs". — [Issue list](https://github.com/ardia-browser/ardia/issues/4544)
- **Plugin connections are not yet distinguishable from the owner.** "Today the socket can't tell a plugin from the owner's `ardia` command." The design (not built) is a per-activity credential handed over on an inherited file descriptor, then allowlisting `PLUGIN_SESSION_METHODS`. — [B/docs/control-socket.md](https://github.com/ardia-browser/ardia/blob/main/docs/control-socket.md) (§ Plugin sessions)
- **The CLI is a separate project.** It lives in `github.com/ardia-browser/plugins` (`plugins/cli`) and is pinned by version and SHA-256 in `apps/browser/official-plugins.json`. On macOS it installs as the "Command Line" plugin and links `~/.local/bin/ardia`. Its clients have `control.py` and `control.rs` readers. — [B/docs/cli.md](https://github.com/ardia-browser/ardia/blob/main/docs/cli.md)

### Inferences
- For dsurf on Windows, the closest equivalent is a **named pipe** (`\\.\pipe\dsurf-<user>`) with an owner-only DACL, `GetNamedPipeClientProcessId` → process image path + Authenticode signer as the "program identity", and a doorbell UI. Ardia's Windows build has no doorbell yet, so dsurf can lead here.
- The `snapshot → refs → hitTest/click → waitSettled` set is a ready-made, proven API shape for agent tool calls. Implementing it **inside the browser process** (not over external CDP) avoids the debugger infobar and the `--remote-debugging-port` attack surface.
- Copy the design ideas, not the code: a self-describing schema catalogue, consent re-checked after awaits, bounded queues with drop counters, the 1 MiB line contract and protocol negotiation.

### Gaps
- I did not read the full method inventory (sections 263–600 of control-socket.md) or the CLI manual in the separate plugins repo.

## 2. Plugin host model and permissions, and how the AI plugin is planned

### Takeaway
Plugins are declarative manifests (`plugin.json`, with a schema in `docs/plugin.schema.json`) with Raycast-like contributions. Code runs out of process: `main` is JS in a sandboxed, always-offline JavaScriptCore helper, and an optional sidecar is any program. UI is a **validated node tree drawn natively by the host**. Permissions are fine-grained and shown on a consent sheet, and activation is lazy. AI is deliberately **only** a first-party plugin built on public extension points (#2463, still open and blocked).

### Cited Findings
- **Design rule:** "anything a first-party plugin needs becomes a public extension point here, never a private hook. AI features ship as a plugin (#2463) through exactly these contributions." — [B/docs/plugins.md](https://github.com/ardia-browser/ardia/blob/main/docs/plugins.md)
- **Issue #2462** ("Plugin host: manifests that contribute processes, commands, panels, settings, hooks and tools") was opened 2026-11-17 and closed 2026-11-18. "The AI plugin is the dogfood." — [Issue #2462](https://github.com/ardia-browser/ardia/issues/2462)
- **Issue #2463** ("AI as a first-party plugin on the plugin host") is **OPEN**: "AI features ship as a plugin, off unless enabled, so the base browser stays AI-free. The plugin runs the stripped T3 runtime as its process (bring your own subscription, MCP) and adds its UI through the plugin host. Blocked on the T3 fork spike and the plugin host." — [Issue #2463](https://github.com/ardia-browser/ardia/issues/2463)
- **Plugin layout:** `plugin.json`; `dist/index.js` (main, run by `ArdiaPluginHost`: JavaScriptCore, out of process, under `sandbox-exec`, always offline, with `fetch` proxied by Ardia and limited to `permissions.network` hosts); an optional `bin/helper` sidecar; themes; and an optional `page/index.html` web panel. A plugin may declare main **or** a sidecar, never both. — [B/docs/plugins.md](https://github.com/ardia-browser/ardia/blob/main/docs/plugins.md)
- **Views are native.** JSX renders through the SDK's own reconciler (no React dependency) into plain nodes, and "Ardia validates that tree and draws it with its own components". Components include List, Detail (Markdown), Form, and others. — [B/docs/plugins.md](https://github.com/ardia-browser/ardia/blob/main/docs/plugins.md)
- **Permissions:**
  - `tabs` (read/write): URLs are stripped of query and fragment unless `fullUrls` is granted.
  - `activePage`: page text and selection, only at command invocation and revoked on tab switch or navigation.
  - `workspace`.
  - `commands`.
  - `storage`: 2 MB total, 256 KB per value.
  - `secrets`: Keychain, 64 items × 16 KB.
  - `network`: false, `*`, or 1–32 host patterns.
  - `state`: events and intents.
  - `control`: turns on full CLI control. The consent sheet warns that this is equivalent to a full DevTools client.

  — [B/docs/plugins.md](https://github.com/ardia-browser/ardia/blob/main/docs/plugins.md)
- **Lazy activation.** `activationEvents` (`onCommand:`, `onView:`, `onUrl:<host>`, `onStartupFinished`, …): "A plugin that isn't needed yet costs nothing: no host process, no memory." A cold start takes a few hundred ms. — [B/docs/plugins.md](https://github.com/ardia-browser/ardia/blob/main/docs/plugins.md)
- **Tools.** Up to 32 per plugin, each with name, title, description (≤200 chars) and a timeout of 1–300 s. They can be called from commands, from the `ardia` CLI and from other plugins (`tools.call`, which cannot escalate past the caller's own grants). JSON in and out, ≤1 MB, at most 16 pending calls. — [B/docs/plugins.md](https://github.com/ardia-browser/ardia/blob/main/docs/plugins.md)
- **Sidecar.** `{"run":[argv], "memoryMB": 256}`, where `memoryMB` (64–4096) is a watchdog threshold, not a hard cap. The channel is **fd 3**, a private Unix socket that speaks the control-socket protocol. — [B/docs/plugins.md](https://github.com/ardia-browser/ardia/blob/main/docs/plugins.md)
- **Sandbox (macOS Seatbelt).** `(deny default)`. Main's host can't fork or exec and has no network. A sidecar gets network only if granted. Never allowed: the home folder, Ardia's data folder, `/Volumes`, IOKit, Apple Events, and similar. Escape tests (`PluginSandboxEscapeTests.swift`) run in CI. — [B/docs/plugins.md](https://github.com/ardia-browser/ardia/blob/main/docs/plugins.md)
- **Platforms:** "Plugins run on macOS. Linux and Windows don't load them yet." A Rust-side `packages/plugin-broker` (a QuickJS host) exists to share plugin policy across hosts. — [B/docs/plugins.md](https://github.com/ardia-browser/ardia/blob/main/docs/plugins.md), [B/docs/cross-platform-core.md](https://github.com/ardia-browser/ardia/blob/main/docs/cross-platform-core.md)
- **Official plugins** are fetched on install, pinned by SHA-256, run from a verified read-only copy (`OfficialPlugins/<name>/<sha256>/`), and auto-update only when the manifest's permissions don't widen. Otherwise an "Update…" consent is required. — [B/docs/plugins.md](https://github.com/ardia-browser/ardia/blob/main/docs/plugins.md)
- **Memory regression from plugins v2.** Issue #3344: the browser process used about 6.5 MB more at 10 tabs in 0.2.48; plugins v2's browser-side code was among the suspects. A maintainer later wrote: "It isn't a leak and it isn't plugins." — [Issue #3344](https://github.com/ardia-browser/ardia/issues/3344)

### Inferences
- dsurf, being AI-first, inverts Ardia's choice (Ardia keeps AI out of the core). The reusable parts are the **capability model**, out-of-process sidecars on an inherited fd or pipe, lazy activation, and "the host renders a validated node tree" (plugins never draw pixels, which keeps RAM and UI consistent).
- On Windows, the equivalent of Seatbelt is an AppContainer or a low-integrity restricted token plus a Job Object (memory and CPU limits), which also gives a hard memory cap. Ardia only has a watchdog threshold.
- Ardia's AI plan (a BYO-subscription agent runtime with MCP as a sidecar process) is not built yet, so there is no prior art to learn from there. dsurf would be ahead.

### Gaps
- I did not read `docs/plugin.schema.json` field by field (49 KB). I also found no public details on the "T3 runtime" or its fork spike beyond the mention in #2463. AGENTS.md mentions "T3's `delegate_task`" as the team's agent orchestration tool.

## 3. Engine integration: how the shell talks to Chromium, tabs and processes, memory, DRM

### Takeaway
Ardia moved from CEF to **its own thin layer inside Chrome's real framework ("ArdiaCore")**: Chrome owns the process and its `Browser`/`TabStripModel`, and every tab is a real Chrome tab. Chrome services are exposed as plain-C `ac_*` calls with JSON arguments. The new Rust app consumes them through a versioned C-ABI vtable (`ardia_engine_api`) loaded with `libloading`. For memory, Ardia relies on **Chrome's own Memory Saver, plus a loaded-tab budget, lazy profile loading and unloading idle profiles**, rather than a custom sleep system. DRM falls back to WebKit/FairPlay on Mac; Linux gets Widevine L3 from the component updater.

### Cited Findings
- **ArdiaCore.**
  - "Chromium runs the process": `ChromeMain` starts with `ACMainDelegate`, and the RN host starts inside Chrome's run loop.
  - Each app window is one Views-backed `ArdiaCoreWindow` holding a Chrome `Browser` per profile, "with no `BrowserView`, tab strip or toolbar".
  - Each tab's `WebContents` view is hosted in the shell's views.
  - Passwords, autofill, extensions and search call Chrome services through `//chrome/browser/ardia`, exported as plain C. "No chrome:// page is scripted."

  — [B/docs/agent-brief.md](https://github.com/ardia-browser/ardia/blob/main/docs/agent-brief.md)
- **Why they left CEF.**
  - A 2026-10-01 spike found that ArdiaCore (about 3,200 lines of their own) works: two profiles in one window, popups as their own tabs, Chrome's autofill and passkey UI, docked DevTools, MV3 extensions.
  - CEF "takes things out of Chrome that ArdiaCore has to put back" and adds CHECKs that assume a `BrowserView`.
  - CEF and ArdiaCore can't coexist in one process, so the migration was done behind an unchanged JS API.
  - The app has run on ArdiaCore since 0.2.22, and CEF left the tree on 2026-10-09 (0.2.31). engine-build.md has a table recording what became of each of CEF's 117 patches.

  — [B/docs/ardiacore-spike.md](https://github.com/ardia-browser/ardia/blob/main/docs/ardiacore-spike.md), [B/docs/engine-build.md](https://github.com/ardia-browser/ardia/blob/main/docs/engine-build.md)
- **JS API (RN app).** `engine.call("domain.verb", args)` / `on("domain.event")`, with one Expo module per domain (Tabs, Windows, Downloads, Permissions, Profiles, Passwords, Autofill, Extensions, …). — [B/docs/agent-brief.md](https://github.com/ardia-browser/ardia/blob/main/docs/agent-brief.md)
- **Rust engine crate (GPUI app).**
  - `crates/ardia-engine` loads the engine with `libloading`.
  - It calls `ac_engine_call(name, profile_dir, args_json, reply_cb, ctx)` and installs an event sink with `ac_engine_set_event_sink(sink, ctx)`, where events arrive as `(topic, json)`.
  - On desktop it uses a versioned vtable `ArdiaEngineApi {version, size, set_event_sink, host_call, engine_call, test_gate_refusal}` exported as `ardia_engine_api`.
  - Windows is `DesktopEngine<ApiTransport>` with `EngineBackend::Windows`.

  — [B/crates/ardia-engine/src/abi.rs](https://github.com/ardia-browser/ardia/blob/main/crates/ardia-engine/src/abi.rs), [B/crates/ardia-engine/src/desktop.rs](https://github.com/ardia-browser/ardia/blob/main/crates/ardia-engine/src/desktop.rs), [B/crates/ardia-engine/src/windows.rs](https://github.com/ardia-browser/ardia/blob/main/crates/ardia-engine/src/windows.rs)
- **The `BrowserEngine` trait** (Rust) is a good reference surface. It includes:
  - `run_with_args`, `default_profile`/`load_profile`/`off_the_record_profile`
  - `sleep_idle_profile`, `unload_idle_profile`
  - `create_window`, `native_window_handle`, `window_host_view`
  - `open_tab`/`restore_tab`/`duplicate_tab`/`adopt_tab`, `native_view_handle(tab)`, `devtools_view_handle`
  - `sleep_if_hidden(tab, secs)`, `sleep_if_unused`, `wake_if_sleeping`
  - `evaluate_js`, `enter_pip`, `begin_tracing`/`end_tracing`, `set_page_script`
  - a `MockBrowserEngine` for UI tests without Chromium

  — [B/crates/ardia-engine/src/lib.rs](https://github.com/ardia-browser/ardia/blob/main/crates/ardia-engine/src/lib.rs)
- **Linux host.** Chromium's `chrome` executable *is* the app. A patch calls `ardia::StartLinuxHost()` from `PostBrowserStart()`. Each browser window gets a `ShellHostView` that overlays a WebView loading `chrome://ardia/` over the `BrowserView` client area, with a privileged bridge `window.__ardiaHost` (`chrome.send("ardiaRequest")`). Further details:
  - All regular windows share **one shell renderer per profile**, using Chromium's privileged-contents process model with no Chromium patch.
  - A shell crash blanks every window, so the shell auto-recovers at most 3 times a minute.

  — [B/docs/linux-port.md](https://github.com/ardia-browser/ardia/blob/main/docs/linux-port.md), [B/docs/cross-platform-core.md](https://github.com/ardia-browser/ardia/blob/main/docs/cross-platform-core.md)
- **Memory.**
  - "Chrome's own Memory Saver, as Helium ships it (2026-10-28; our timed and memory-pressure sleep sweep is gone)". It is on by default with Chrome's three modes (Moderate 6 h, Balanced 4 h, Maximum 2 h) and an "Always keep these sites active" list.
  - Chrome's `DiscardEligibilityPolicy` protects visible, audible, PiP, capturing and form-input tabs.
  - A **loaded tab budget** has sat on top since 2026-11-14 (#1680).
  - README: "Background tabs past your latest five freeze, and sleep after half an hour."

  — [B/docs/dia-feature-parity.md](https://github.com/ardia-browser/ardia/blob/main/docs/dia-feature-parity.md) (row "Tab discarding"), [README](https://github.com/ardia-browser/ardia/blob/main/README.md)
- **Lazy profiles (#801).** Only the profiles shown are loaded at launch. Measured physical footprint at 60 s idle: 2 profiles 499 → 363 MiB, 4: 822 → 351, 8: 1492 → 393. "Unload inactive profiles" (#1367) unloads a profile with its extensions after 5 min to 2 h. — [B/docs/dia-feature-parity.md](https://github.com/ardia-browser/ardia/blob/main/docs/dia-feature-parity.md)
- **Busy background tab warning.** Every 10 s while a loaded tab is hidden, Ardia reads its renderer child processes' CPU time. — [B/docs/dia-feature-parity.md](https://github.com/ardia-browser/ardia/blob/main/docs/dia-feature-parity.md)
- **Benchmarks (2026-10-16, Mac).**

  | Measure | Ardia 0.2.37 | Helium | Chrome 155 | Dia |
  | --- | --- | --- | --- | --- |
  | Memory, 1 tab | **290 MB** | 375 MB | 370 MB | 480 MB |
  | Memory, 10 tabs | 763 MB | 776 MB | **692 MB** | 1273 MB |
  | Memory, 20 tabs | 1183 MB | 1125 MB | **919 MB** | — |
  | Idle CPU, 1 tab | 0.20 % | — | — | — |
  | Cold launch → window | 358 ms | — | — | 2262 ms |

  At 10–20 tabs Chrome wins: Ardia's lead is only in the base footprint. — [B/docs/perf/vs-browsers.md](https://github.com/ardia-browser/ardia/blob/main/docs/perf/vs-browsers.md)
- **Open memory issues:**
  - #1993: Memory Saver can discard a page with unsaved beforeunload work, an open pop-up or a live connection.
  - #2050: Windows Memory Saver can't see in-use pages (workers, sockets, streams, uploads).
  - #3943: a discard veto uses up Memory Saver's single timer for that tab.
  - #4914: page preview in the hover card vs. memory.
  - #1043: benchmark tooling for startup memory.

  — [Issues](https://github.com/ardia-browser/ardia/issues?q=is%3Aopen+memory)
- **DRM.** "Ardia has no Widevine support: Google licenses the CDM and VMP signing to browsers, and Ardia has neither, so DRM sites open in WebKit" (FairPlay on Mac, switchable per site). On Linux, Widevine "comes from the component updater as software L3". The series has a `chromium-widevine-without-cdm.patch`. — [B/docs/dia-feature-parity.md](https://github.com/ardia-browser/ardia/blob/main/docs/dia-feature-parity.md), [B/docs/linux-port.md](https://github.com/ardia-browser/ardia/blob/main/docs/linux-port.md), [B/engine/patches/series](https://github.com/ardia-browser/ardia/blob/main/engine/patches/series)
- **Freeze watchdog.** `CFRunLoopObserver`-based detection of 250 ms+ stalls with no timer (zero idle cost), plus sampling of the stuck thread. Freezes are recorded into 20 fixed 4 KB slots. — [B/docs/perf/README.md](https://github.com/ardia-browser/ardia/blob/main/docs/perf/README.md)

### Inferences
- **For dsurf (Rust, Windows first), the most transferable architecture is Ardia's desktop model** (Chromium is the host process, with a thin C++ layer inside `//chrome/browser/<yours>` exporting a JSON-over-C-ABI vtable) combined with **the GPUI app's Rust side**: a `BrowserEngine` trait with a mock backend, a `libloading` loader, versioned ABI structs (`version`, `size`), and replies and events as JSON strings. This keeps the ABI tiny and stable across Chromium bumps.
- Two process topologies exist: (1) Chromium hosts the UI (Linux and Windows WebUI) or (2) a native app hosts Chromium's views (Mac RN and GPUI). On Windows, Ardia chose (1).
- For a Rust-native UI (GPUI or other) on Windows, dsurf would be doing something Ardia has not shipped. The GPUI crates include `gpui_windows`, but Windows releases are still the WebUI shell.
- **RAM lessons.**
  - Ardia's 1-tab win comes from base-footprint work: lazy profiles, a de-Googled build and no CEF. Per-tab cost is Chromium's, and Chrome beats Ardia at 10–20 tabs.
  - dsurf's low-RAM goal must therefore focus on **aggressive discarding** (a loaded-tab budget plus Memory Saver), **lazy and unloaded profiles**, a **single shared UI renderer**, and **site-per-process tuning**.
  - Ardia dropped its custom sleep sweep in favour of Chrome's Memory Saver, a hint that a hand-rolled discarder is costly to get right.
- **Widevine** is a hard business blocker for any small Chromium fork. Plan for it early (Linux and Windows component-updater L3 may work unsigned for some sites; VMP signing is needed for others).

### Gaps
- I did not measure Windows RAM numbers. windows.md lists only latency targets (launch 451 ms, tab switch 9 ms, new tab 78 ms). I did not find Ardia's Windows Widevine status; windows.md had no "Widevine" hit.

## 4. Build and maintenance: Chromium updates, prebuilt engines, CI, rebuild time, team, patch count

### Takeaway
Ardia sits on **Helium (itself on ungoogled-chromium) + its own ordered series** (135 `chromium` patches + 4 code "layers" in `engine/patches/series`, plus 60 lines of Windows-only `series-win`). It follows Helium's releases (roughly weekly Chromium bumps), builds incrementally on Blacksmith CI with sticky disks, and publishes **prebuilt engines keyed by a content hash of `engine/`**, so app developers never build Chromium. A fresh build takes about 2–2.5 h on an M5 Pro, and full local builds take 2.5–5 h.

### Cited Findings
- **Patch series.** `engine/patches/series` holds 135 `chromium <patch>` lines and 4 `layer` lines (`engine/chromium`, `engine/ardiacore`, `engine/ardiacore-linux`, `engine/ardiacore-desktop`). Lines carry platform selectors (`all`, `mac`, `linux`, `linux,win`). Patches apply with no fuzz (`git apply`, exact context). Each patch needs a docs row stating when it can be removed (a test enforces this). — [B/engine/patches/series](https://github.com/ardia-browser/ardia/blob/main/engine/patches/series), [B/docs/engine-build.md](https://github.com/ardia-browser/ardia/blob/main/docs/engine-build.md)
- **`series.py`.** Its `check` command applies the whole series strictly to a recorded base and compares every touched file byte for byte with the tree, which catches edits made in the tree but not in a patch. Other commands: `capture-base`, `materialize --until <patch>` (to remake a patch) and `files`. Series-base archives are published so CI can check without a full tree. — [B/docs/engine-build.md](https://github.com/ardia-browser/ardia/blob/main/docs/engine-build.md)
- **Build steps and times (M5 Pro).**
  1. Sync: about 40 min, 30 GB.
  2. gn args.
  3. Apply Helium's series (pinned, no fuzz, with a skip list).
  4. Apply Ardia's series.
  5. Build `chrome_framework`: "first build 2.5 h (official, ThinLTO, PGO)", 2 h for Chromium 156.

  Disk is about 45 GB (13 GB out dir). — [B/docs/engine-build.md](https://github.com/ardia-browser/ardia/blob/main/docs/engine-build.md)
- **Chromium bumps.**
  - The live tree went Chromium 156 (2026-10-25) → 156.0.8078.79 (10-31) → 157.0.8103.38 (11-09) → 157.0.8103.50 (11-12) → 158.0.8127.88 / Helium 0.22.4 (11-24).
  - The pins (`env.sh`, `helium-pins.ini` ×2, Windows `prebuilt.json`) are cross-checked by `upstream-pins.mjs --check`.
  - A Monday "Upstream pins" workflow opens or updates a single tracking issue when Helium or Chromium is ahead.
  - A second tree can be built beside the live one for a major bump.

  — [B/docs/engine-build.md](https://github.com/ardia-browser/ardia/blob/main/docs/engine-build.md)
- **Engine CI.** It builds incrementally "in minutes instead of a 2.5–5 hour local build":
  - Linux x64 and **Windows x64 (cross-built)** run on `blacksmith-32vcpu-ubuntu-2404` with sticky disks.
  - macOS arm64 runs on `blacksmith-12vcpu-macos-27`, carrying the tree in split 3 GiB Actions artifacts.
  - Windows arm64 is built locally on a Mac mini.
  - Incrementality depends on preserving file mtimes (siso).

  — [B/docs/engine-ci.md](https://github.com/ardia-browser/ardia/blob/main/docs/engine-ci.md)
- **Windows engine.** x64 is **cross-built from Linux (WSL2 Ubuntu)**, "Linux is Chromium's supported host for Windows cross builds". ARM64 can't be built on x86_64 because V8's `mksnapshot` arm64 simulator produces crashing snapshots, so it is built on an ARM Mac. A Windows tree needs about 52–85 GB. — [B/docs/engine-build-windows.md](https://github.com/ardia-browser/ardia/blob/main/docs/engine-build-windows.md)
- **Engine keys and prebuilts.**
  - `engine/engine-key.py` hashes everything under `engine/`, projected per platform (mac, linux, win).
  - The app build downloads the matching prebuilt engine (about 110 MB on Mac), checked against `prebuilt-engines.tsv`. `fetch-engine.sh --nearest` falls back to the nearest one.
  - Engine releases are published as `engine-<hash>` and `windows-engine-<date>-N` prereleases (many per day in late Nov 2026).

  — [README](https://github.com/ardia-browser/ardia/blob/main/README.md), [B/docs/cross-platform-core.md](https://github.com/ardia-browser/ardia/blob/main/docs/cross-platform-core.md), [Releases](https://github.com/ardia-browser/ardia/releases)
- **Team.**
  - Commit authors in the recent clone history: "Mantra Patel"/"Mantra"/"mantrakp04" (~825 commits), "Shivam Sharma"/"shivam" (~208), Araeyn (~47), and a long tail.
  - The GitHub contributors API returns 70.
  - The owner works with heavy AI-agent orchestration: AGENTS.md describes Opus subagents, Codex second-opinion reviews (capped at 2 rounds), build locks across agents, three Macs (`mbp1`, `mbp2`, `mini`) and a Windows box (`msi`).

  — [B/AGENTS.md](https://github.com/ardia-browser/ardia/blob/main/AGENTS.md), [contributors API](https://api.github.com/repos/ardia-browser/ardia/contributors)
- **Engineering hygiene.**
  - Clippy `perf` is denied workspace-wide.
  - ast-grep rules for GPUI forbid blocking or sleeping in render, dropped tasks and subscriptions, `weak.upgrade().unwrap()`, and lists outside a virtual list.
  - An always-on profiler with log-bucket histograms runs in release.
  - Debug builds run a "strict mode".

  — [B/Cargo.toml](https://github.com/ardia-browser/ardia/blob/main/Cargo.toml), [B/docs/gpui-checks.md](https://github.com/ardia-browser/ardia/blob/main/docs/gpui-checks.md), [B/docs/perf/README.md](https://github.com/ardia-browser/ardia/blob/main/docs/perf/README.md)

### Inferences
- For dsurf, the most valuable tooling to replicate is:
  - a **strict no-fuzz patch series with a byte-for-byte `check`**
  - **one "removable when" note per patch**
  - **content-hashed prebuilt engines**, so Rust UI work never waits for Chromium
  - **Windows cross-builds from Linux**, which fits the WSL dev box
  - a **scheduled upstream-pin watcher**
- Building on Helium or ungoogled-chromium buys de-Googling but ties your cadence to theirs. Ardia rebases about weekly. Budget a 32-vCPU CI box with a persistent disk; per-PR from-scratch builds are infeasible.

### Gaps
- I couldn't determine CI costs or the size of Helium's own patch count in their tree. "Time per rebuild" for a Chromium *major* bump in human hours isn't documented beyond the compile times.

## 5. Repo health

### Takeaway
The project is extremely active and young (created 2026-06-19, about 3.4k stars). It ships releases every 2–6 days plus nightlies, with many engine prereleases a day. It has a large backlog (about 1,500 open issues + PRs), and crash and stability issues dominate the open bugs.

### Cited Findings
- **Repo stats.** Created 2026-06-19T19:56Z; 3,401 stars; 438 forks; 1,522 open issues+PRs; last push 2026-11-30; licence GPL-3.0. — [GitHub API](https://api.github.com/repos/ardia-browser/ardia)
- **Stable releases:** v0.2.33 (10-12), 0.2.34 (10-12), 0.2.35 (10-13), 0.2.36 (10-15), 0.2.37 (10-16), 0.2.38 (10-19), 0.2.39 (10-22), 0.2.40 (10-24), 0.2.41 (10-26), 0.2.42 (10-27), 0.2.43 (10-31), 0.2.44 (11-04), 0.2.45 (11-10), 0.2.46 (11-13), 0.2.47 (11-20), 0.2.48 (11-22), 0.2.49 (11-27, Latest). 0.2.50-nightly.1 came out 11-30. — [Releases](https://github.com/ardia-browser/ardia/releases)
- **v0.2.49 assets:** a Mac DMG and zip with Sparkle deltas; Linux AppImage, deb, rpm, flatpak and tar.xz; **Windows x64 and arm64 `setup.exe`**; a Windows source tarball; and the CLI tarball. — [v0.2.49](https://github.com/ardia-browser/ardia/releases/tag/v0.2.49)
- **Open crash and stability themes:**
  - #2097 (crash about 3 s after launch); #2137 (crash on every launch on macOS 27.2); #3565 (logging in with Google crashes).
  - #4477 (all page content goes black mid-session); #4497 and #4406 (Linux Wayland use-after-free SIGSEGVs).
  - #2570 (Windows: Hermes crash after relaunch); #3665 (Windows browser-process crash leaves no report).
  - #4919 and #4759 (sync ordering and data loss); #4912 (Arc import crashes); #4544 (crash when an agent opens about 14 tabs); #5115 (GPUI: closing a window with background pages crashes).
  - Perf: #1089 (tab switching sometimes takes over a second).

  — [Issues](https://github.com/ardia-browser/ardia/issues)
- **Commit cadence.** The 200-deep clone's first-parent history spans only 2026-11-22..30, and more than 1,000 commits were reachable since 11-23 (merged PR numbers had reached #5230). — clone of [repo](https://github.com/ardia-browser/ardia)

### Inferences
- Velocity is AI-agent-driven and high, but the steady flow of crash issues (Hermes and RN on Windows, UAFs on Linux, sync ordering) shows the cost of three hosts and a JS runtime in the browser process. That supports dsurf's single-language (Rust) shell.

### Gaps
- I did not compute a precise issue-theme histogram or the mean time to close.

## 6. Windows plans and status

### Takeaway
Windows **ships** (since about Nov 2026; issue #351 closed 2026-11-15) as the **Chromium WebUI shell**: `Ardia.exe` is Chromium's launcher plus `chrome.dll`, serving the shared TypeScript UI from `chrome://ardia/`. A React Native Windows app was built, then **deleted (#4143)** in favour of this model. Ardia plans "one shared Rust core + two hosts" (macOS native, and desktop WebUI for Linux and Windows).

### Cited Findings
- "Windows is the Chromium WebUI shell: Chromium is the app and serves the shared desktop UI (`apps/desktop`, its `--mode win` build) from `chrome://ardia/`, as on Linux… The React Native Windows app (`apps/browser/windows`, `packages/expo-windows`) was deleted in #4143." — [B/docs/windows.md](https://github.com/ardia-browser/ardia/blob/main/docs/windows.md)
- **WebUI pilot results** (100% and 150% DPI):
  - A frameless window with DWM shadow and rounded corners.
  - `WM_NCHITTEST` mapping, including `HTMAXBUTTON` over the HTML maximize button so the **Snap Layouts flyout** works.
  - Ctrl+L focus handoff between the shell and the page.
  - Aero Snap, Win+arrow shortcuts and single-instance behaviour.
  - Close → all engine processes gone in 0.6 s.

  "Blockers: None fundamental." — [B/docs/windows.md](https://github.com/ardia-browser/ardia/blob/main/docs/windows.md)
- **Windows-only pieces** (Track 4): Mica and rounded corners through DWM attributes; DPAPI for secrets; Chromium's toast bridge with an AUMID; default-browser and Run keys; an **Inno Setup** installer; an Ed25519-signed update manifest (`windows-update.json` + `.sig`) verified in Rust (`ardia-update-core`). — [B/docs/cross-platform-core.md](https://github.com/ardia-browser/ardia/blob/main/docs/cross-platform-core.md)
- **Shared Rust core (Track 1, `packages/core-rs`).**
  - Crates: `ardia-crypto`, `ardia-sync-core` (byte-compatible vault on macOS, Linux, Windows and Android), `ardia-import-core` (Netscape HTML, Chromium bookmarks, SNSS, Firefox, Arc and Dia sidebars, Chromium v10/v11 blobs), `ardia-update-core`.
  - ABI: one `extern "C"` surface with a cbindgen header verified in CI, opaque handles + `(ptr,len)` buffers zeroed on free, JSON results, `panic = "abort"`, "no globals, no threads, no I/O", and an `ardia_status` enum.

  — [B/docs/cross-platform-core.md](https://github.com/ardia-browser/ardia/blob/main/docs/cross-platform-core.md)
- **Data migration.** Moving data from the RNW shell to WebUI required migrating Run keys and login items with `StartupApproved` state, plus a `ardia-webui-migrate.exe` tool. — [B/docs/windows.md](https://github.com/ardia-browser/ardia/blob/main/docs/windows.md)
- **Windows feature gaps.**
  - Plugins aren't loaded on Windows.
  - No control-socket doorbell or `control.devtoolsEndpoint` on Windows; `tabs.diagnostics`/`tabs.input` are macOS only.
  - Window geometry methods are pending.
  - Open issues: #1678 (a closed tab outlives its close with a beforeunload prompt), #2050 (Memory Saver can't see in-use pages), #4619 (links don't open in a new tab on 0.2.49).

  — [B/docs/plugins.md](https://github.com/ardia-browser/ardia/blob/main/docs/plugins.md), [B/docs/control-socket.md](https://github.com/ardia-browser/ardia/blob/main/docs/control-socket.md), [Issues](https://github.com/ardia-browser/ardia/issues)

### Inferences
- Ardia's Windows path validates that **Chromium can be the host on Windows**, with native caption and snap behaviour reachable through `WM_NCHITTEST` tricks. dsurf (Rust) would host Chromium's views inside a Rust-owned Win32 window, or embed its Rust UI in Chromium. Ardia's Windows experience suggests the *RN-in-front, Chromium-behind* split was abandoned on Windows (complexity, crashes in Hermes).
- If dsurf wants a Rust-native UI, its closest prior art is Ardia's **GPUI Mac app** (Rust UI + Chromium framework via the C ABI), not its Windows build.

### Gaps
- I did not read the "Engine in the app" section (windows.md lines 47–492) in full: launcher layout, sandbox and installer details.

## 7. Feature list vs Dia, and what to adopt or avoid for dsurf

### Takeaway
Ardia tracks parity with Dia row by row (about 370 ✅ rows, with AI rows deliberately ⏸). Its distinctive non-AI features are worth stealing as ideas. Its main pitfalls are multiple UI runtimes, GPL entanglement, DRM, and Chromium's per-tab memory floor.

### Cited Findings
- **Parity audit.** It covers Dia 1.49.1/1.50. Legend: ✅ done, 🧪 needs a human, 🟡 partial, ❌, ⛔ blocked, ⏸ AI deferred. A grep counts about 370 ✅ table rows, 11 🧪 and 1 ❌. Still blocked: Widevine in Chromium, Dia's sidebar import and iCloud Keychain passkeys. — [B/docs/dia-feature-parity.md](https://github.com/ardia-browser/ardia/blob/main/docs/dia-feature-parity.md)
- **README features:**
  - The address bar in the sidebar; split view with up to 3 panes; auto-PiP on tab switch.
  - Chrome Web Store extensions; the full built-in uBlock Origin; per-profile colours and logins, with swipe to switch.
  - "Little Ardia" mini window; drop a tab on a tab to group; importing from 10+ browsers, including Arc spaces.
  - Gradient themes; E2E sync through the user's own iCloud Drive ("No server of ours").
  - A command bar (⌘L) with calculator and `doc.new` shortcuts; Tidy (sweep untouched tabs); clean-link copy; tab napping; idle under 0.5% CPU; self-update (Sparkle).

  — [README](https://github.com/ardia-browser/ardia/blob/main/README.md)
- **Air Traffic Control** routes links from other apps to profiles and windows by rules (`air-traffic.json`). — [B/docs/automation.md](https://github.com/ardia-browser/ardia/blob/main/docs/automation.md)
- **Licensing.** "Ardia as distributed is licensed under the GNU GPL v3, because its engine is built with GPL-3.0 patches. Ardia's own source files are under the Apache License 2.0." It carries some of CEF's BSD-3 patches and bundles uBlock Origin. — [README](https://github.com/ardia-browser/ardia/blob/main/README.md)
- **The GPUI Rust app** (`crates/ardia-app`, 112k lines of Rust in its top-level `src/*.rs` files) ships as the Mac nightly. It reads the RN app's data formats in place, with no conversion (`session.json` v11, the sync store). Sparkle updates move users between the two apps in either direction. — [B/docs/releasing.md](https://github.com/ardia-browser/ardia/blob/main/docs/releasing.md)

### Inferences
**Adopt (ideas only, no GPL code):**
1. A Chrome-native host layer instead of CEF. Keep Chrome's `Browser`/`TabStripModel`, autofill, passwords and extensions, and export them as a small JSON-over-C-ABI vtable that Rust loads (version and size fields, an event sink, a mock engine for tests).
2. Base-footprint savings: lazy profile loading, idle-profile unload, a loaded-tab budget on top of Chrome Memory Saver, and one shared renderer for all UI shells.
3. The agent API: a local IPC with a self-describing schema catalogue and engine-side `snapshot/refs/hitTest/click/waitSettled/screenshot` (offscreen). Add decide hooks with deadlines, and a password-blind "agent vault" (#3429).
4. Security posture: control is off by default, the program's code identity is checked with a doorbell prompt, consent is re-checked after awaits, secrets never go out over IPC, private tabs are refused, and per-tab diagnostics use bounded rings.
5. Plugins: manifest capabilities, lazy activation, out-of-process sidecars over an inherited fd or pipe, and a host-rendered validated UI tree.
6. Build: a no-fuzz series with a byte-for-byte check, "removable when" notes, content-hashed prebuilt engines, Windows x64 cross-builds from Linux, and a weekly upstream-pin bot.
7. Perf culture: interleaved A/B benchmarks against Chrome and Helium, a freeze watchdog, always-on histograms, and lints that forbid blocking in render.

**Avoid (pitfalls):**
- Three UI runtimes (RN macOS, WebUI, GPUI), which forced rewrites. Windows RNW was built and then deleted.
- A JS engine (Hermes) in the browser process, a recurring crash source.
- Making GPL-3.0 inevitable by basing the build on GPL-licensed patches. Helium is GPL-3.0; if dsurf wants a permissive licence, base on ungoogled-chromium (BSD-3) or plain Chromium.
- Counting on Widevine: Ardia still has none.
- Expecting your own tab sleeper to beat Chrome's: Ardia retired its own.
- Doorbell and identity checks that are Mac-only, leaving Windows less protected.

### Gaps
- The licence of Helium's patches is stated here only through Ardia's README ("GPL-3.0 patches"). Verify Helium's licence separately. I did not verify whether ungoogled-chromium's own patches are BSD-3.
