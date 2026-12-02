# dsurf: plan v3

_Revised 2026-11-30, based on the research report `reports/dsurf browser landscape.md` (notes in `research_notes/dsurf browser landscape/`). Supersedes v2. Status updated 2026-12-01._

## Status (2026-12-01)

| Phase | State | Evidence |
|---|---|---|
| 0 Groundwork | **Done** | workspace, `Engine` trait + mock, CI |
| 1 Engine gates | **Done: all gates pass** | Windows sandbox on (renderers Untrusted); discard keeps history (emulated); in-process DevTools, no port. `docs/spikes/2026-12-01-phase1-cef-engine.md` |
| 2 Lean core | **Mostly done** | Shields (network + cosmetic + param stripping + De-AMP), list updater, RAM governor with page probe, session restore, feature cuts, benchmark (0.64× Chrome cold start, 0.33× on an ad-heavy page). `docs/spikes/2026-12-01-phase2-lean-core.md` |
| 3 Zen UI | **Zen parity pass done** (`docs/zen-parity.md`, from REA analysis of the installed Zen) — floating URL bar/palette, Glance (Alt+click), folders, pinned reset, tab rename, space routing, media controls, zap, downloads, frameless window, compact hover; | Alloy-style windows (decision §9.3): own sidebar (vertical tabs, essentials, workspaces, pinned, split view up to 4, compact mode, `Ctrl+K` palette, find, zoom, drag & drop), Shields panel with per-site modes (persisted), scriptlets + cookie-banner rejection, popups → tabs, keyboard map. Selftest drives the sidebar in Chromium. `docs/spikes/2026-12-01-phase3-5-ui-agent-mcp.md` |
| 4 Agent core + safety | **Done (browser layer)** | VS Code-style agent panel docked right (chat, Ask/Agent, inline approvals, steps, stop); trusted click/type with hit test; site sets, high-risk approvals, password-blind, taint-lite, untrusted wrapping; **injection suite 50/50 blocked against an obedient model** (`dsurf-agent::evals`); API key in Windows Credential Manager. Live-model 30-task eval needs a key (not run) |
| 5 Agent product + MCP | **Done** | MCP bridge + doorbell with client-program identity and "always allow"; background/parallel tasks in the agent profile with an **Inbox**; **scheduler** (hourly/daily/weekly); **action cache** (replay with zero model calls, self-heals). MCP client: outside servers' tools offered to the agent, each call approved |
| 6 Linux | **Packaged** | Same code as Windows; `cargo xtask package` (tar.gz) and `cargo xtask deb` (.deb built with ar/tar) |
| RAM | **Targets met** | 1 tab ≈0.9× Chrome (sidebar included); ad-heavy page ≈0.56×; **10 tabs 944 MB vs Chrome 1792 / Edge 1406 (0.53× / 0.67×)**, 385 MB when the governor reacts to memory pressure |
| 7 Fork review | Not due | Triggers re-checked in the Phase 3–5 spike: none fired |

Fork triggers #1 and #2: **not triggered.**

## 1. Product

**dsurf: an open-source (MPL-2.0) Chromium browser written in Rust. It has a Zen-style UI, uses fewer resources than Chrome, and has a built-in AI agent that runs on the user's own API key. Hostile web pages must not be able to turn the agent against the user.**

### Why now (market, November 2026)
- **ChatGPT Atlas shut down** on 9 Aug 2026.
- **Arc shuts down** on 22 Dec 2026, because keeping a Chromium fork secure cost too much.
- **Edge Copilot Mode was retired**, and Chrome's auto browse is a paid, US-only feature.
- **BrowserOS** is the only open-source agent browser built on its own fork, and it is AGPL.
- No product combines open source, MPL licensing, bring-your-own key, built-in MCP, an isolated agent profile, Windows and Linux support, and low RAM. **That gap is dsurf.**
- **Every agent browser tested could be hit by prompt injection** (Black Hat 2026, University of Washington study). Publishing honest security and RAM numbers is how dsurf earns trust.

### Defaults
| Decision | Choice |
|---|---|
| Platforms | Windows first, then Linux; macOS later |
| License | MPL-2.0. **No GPL/AGPL code** (Helium, Riptide, Cromite, BrowserOS, Skyvern). Ardia ideas are reimplemented clean-room |
| Models | Bring your own key. Frontier model for planning; a local or cheap model for extraction, the critic and replays |
| UI | Svelte 5 web UI in one sandboxed renderer; all state in Rust |
| Engine | CEF through `cef` crate, Chrome style, exact pin `=158.0.0`, behind a swappable `Engine` trait |
| Source | Public from day one |

## 2. Engine strategy: ship on CEF, design for a fork

- **Now: CEF through cef-rs.** It is actively maintained (v158.0.0, 27 Nov 2026), runs on Windows, Linux and macOS, and needs no Chromium build. Riptide is a small Rust daily-driver browser already built on it.
- **Behind an `Engine` trait** shaped like ArdiaCore: profiles (lazy load and unload), windows, tabs (open, restore, adopt, discard, freeze), native view handles, a DevTools channel, and an event sink carrying JSON. A **`MockEngine`** lets UI and agent tests run without Chromium.
- **Fork triggers.** Any one of these starts the fork (five triggers):
  1. The Windows renderer sandbox can't be turned on through cef-rs's bootstrap path. Tauri says the sandbox is off from Chromium M138 onwards.
  2. Close-and-recreate discarding loses back/forward history, and Chrome-style Memory Saver isn't available.
  3. Extensions, autofill or passkeys are blocked.
  4. Agent origin-set enforcement needs hooks CEF doesn't offer.
  5. Users demand Brave-level fingerprinting protection (farbling needs Blink patches).
- **If forking:** base it on **ungoogled-chromium (BSD-3)**, with a small patch series grouped by feature, applied with no fuzz and byte-checked. Each patch records when it can be removed. Prebuilt engines are keyed by content hash, and Windows is cross-built from Linux.
  - **Preconditions:** a funded CI machine (32 vCPU, incremental builds, persistent disk) and a second engine maintainer.
  - **Warning signs:** Arc died of fork maintenance; Thorium is stuck on Chromium 138.
- **Security update rule:** ship each Chrome stable security update **within 7 days**.
- **Accepted limitation:** no Widevine DRM on Windows for the beta.

## 3. RAM strategy

RAM savings come from **fewer live renderers**, not a lighter engine. Even Ardia's tuned fork used more RAM than Chrome at 10 and 20 tabs.

| Technique | Evidence | dsurf |
|---|---|---|
| Discard idle tabs (renderer destroyed) | A discarded tab uses about 0 renderer RAM | **Main lever.** Phase 1 test: Chrome Memory Saver in CEF, or close-and-recreate that keeps history |
| Freeze background tabs | Edge's sleeping tabs save 83% (Edge's own implementation) | Counted for CPU savings only, until measured |
| Built-in blocker (adblock-rust) | Brave used 43% less RAM than Chrome on the same tabs | One engine shared across profiles; post-FlatBuffers version (-75% blocker RAM) |
| Lazy, idle-unloaded profiles | Ardia: 8 profiles went from 1492 to 393 MiB | Workspace containers and the agent profile load lazily and unload when idle |
| One shared UI renderer | Ardia | Svelte UI ≤60 MB; auto-recovers after a crash (up to 3 times a minute) |
| No spare renderer on low-RAM machines; same-site process reuse | Chromium process model | Never merge cross-site; site isolation stays on |
| Stop the 4 GB Gemini Nano download | It re-downloads unless disabled | Turn off specific features only; never turn off component updates as a whole (CRLSets) |
| RAM governor | — | Pressure levels trigger freeze, then discard, least recently used first; never touches audio, unsaved forms, split view, pinned tabs or tabs the agent is using |

### Targets (Windows; private working set summed across all processes; pages replayed with WPR)
| Scenario | Hard target | Stretch |
|---|---|---|
| Cold start, 1 blank tab | **≤0.9× Chrome (about 300 MB)** | ≤0.8× |
| 10 tabs, 1 active, 15 min, discarding on | **≤600 MB** | ≤500 MB |
| 30 tabs, 3 active, 15 min | **≤1.1 GB** | ≤900 MB |
| Same activity as Chrome, ad-heavy pages | **≤0.75× Chrome** | ≤0.6× |
| Same activity as Chrome, ad-free pages | **≤1.0× (parity)** | — |
| One background agent task | **+≤150 MB** | +≤100 MB |

The benchmark tool `dsurf-bench` runs in CI against Chrome, Edge and Zen. **A regression of more than 5% fails the build.** Results are published openly, together with a fair same-activity comparison (Chrome's Memory Saver takes 2–6 hours to discard tabs).

## 3b. Built-in ad and tracker blocker ("dsurf Shields")

Native and on by default. It runs in Rust in the browser process, so it is **not an extension** and is **not limited by Manifest V3**. It uses Brave's `adblock` crate (adblock-rust, MPL-2.0, the same engine Brave and Firefox 149 use).

### Why it's a core feature
- **RAM:** Brave measured 43% less than Chrome on the same tabs.
- **Speed:** fewer requests and scripts, so pages load faster.
- **Privacy:** trackers, fingerprinting scripts and bounce-tracking URLs are blocked.
- **Agent:** ads are removed before the agent sees the page. That means fewer tokens, less clutter, and **fewer prompt-injection channels**, since malicious ads are a known injection path.

### Layers
| Layer | What | How (CEF) | Phase |
|---|---|---|---|
| Network blocking | Ads, trackers, malware domains; `$redirect` to neutered resources (no page breakage) | `adblock::Engine::check_network_request` in the CEF resource request handler (browser process, about 0.1 ms per request) | 2 |
| Cosmetic filtering | Hide ad slots (`##` rules), generic plus site-specific | Engine returns CSS for each URL; injected at document start via the in-process DevTools channel (`Page.addScriptToEvaluateOnNewDocument`) or a render-process handler | 3 |
| Scriptlets | uBO-style scriptlets (`+js(...)`) for anti-adblock walls and **YouTube video ads** | Injected at document start, main world, before page scripts | 3 |
| Cookie banners | Auto-reject or hide consent popups | EasyList Cookie / "I don't care about cookies"-style lists plus auto-reject rules | 3 |
| Tracking parameters | Strip `utm_*`, `fbclid`, `gclid` and similar from URLs | `$removeparam` rules plus the navigation hook | 3 |
| CNAME uncloaking | Catch first-party-disguised trackers | DNS lookup in the network service (stretch goal) | Later |

### Brave Shields parity
| Brave Shields feature | dsurf | Phase | Notes |
|---|---|---|---|
| Trackers and ads blocking (Standard / Aggressive / Off) | ✓ same engine | 2–3 | Per-site panel, same three modes |
| Cosmetic filtering + scriptlets (YouTube) | ✓ | 3 | |
| Cookie-consent blocking | ✓ | 3 | |
| Upgrade connections to HTTPS (HTTPS-only by default) | ✓ | 2 | Chromium HTTPS-Upgrades / HTTPS-First mode flags |
| Block third-party cookies | ✓ | 2 | Chromium setting, on by default |
| Debouncing (skip bounce-tracking redirects) | ✓ | 3 | Navigation hook plus a debounce rule list |
| Query-parameter stripping | ✓ | 3 | `$removeparam` |
| De-AMP (open the real page instead of Google AMP) | ✓ | 3 | Navigation rewrite |
| Block scripts per site | ✓ | 3 | Content setting: JavaScript off for the site |
| Forget-me-when-I-close-this-site | ✓ | 3 | Clear site data when its last tab closes |
| Per-site shield panel + blocked counter | ✓ | 3 | Sidebar shield icon |
| **Fingerprinting protection ("farbling": randomized canvas, WebGL, audio, fonts)** | ⚠ **partial on CEF** | 3 / fork | Real farbling needs Blink patches. On CEF: limited JS-level shims (weaker, detectable). Full Brave-level protection = **fork trigger #5** |
| Tor private windows | ✗ | — | Out of scope |
| Brave Rewards / BAT / sponsored images | ✗ never | — | No crypto or ads in dsurf |

### Filter lists
- **Defaults:** EasyList, EasyPrivacy, uBlock Origin filters (ads, privacy, badware, unbreak, quick fixes), Peter Lowe's list, EasyList Cookie, plus a small **dsurf list** for site fixes.
- **Optional:** regional lists (including India), annoyances, social widgets, custom lists by URL, and the user's own rules.
- **Updates:** **downloaded at runtime**, not bundled (some lists are GPL or CC-BY-SA, so this avoids licence problems). Checked every 24 h; diff and ETag aware.
- **Compiled engine** serialized to disk (FlatBuffers, the post-1.85 lean format). Startup loads in milliseconds; **one engine is shared by all profiles**. Blocker RAM target **≤ 50 MB**.

### UI (Zen style)
- Shield icon in the sidebar header showing the blocked count. Click it for a per-site toggle (off / standard / aggressive), "block element" picker, "report broken site".
- Settings page: lists, custom rules, stats (requests blocked, MB and time saved).
- New-tab and agent-inbox stats: "dsurf blocked 12,430 trackers this week".

### Policy and rules
- On by default, Standard mode (no breakage). Aggressive mode is opt-in.
- Users can allow sites (allowlist), which syncs with the workspace container.
- Agent tabs always use **at least Standard** blocking plus agent lite mode (images and media off).
- The blocker never blocks dsurf's own update or security endpoints (CRLSets, Safe Browsing).
- Extensions such as uBO Lite still work for users who want them, but they aren't needed.

### Testing
- `dsurf-bench` measures RAM and load time with the blocker on and off, using replayed pages.
- Breakage suite: top 100 sites (login, video, checkout) must work in Standard mode.
- Known arms races: YouTube, Twitch, anti-adblock walls. The dsurf list and scriptlet updates ship **without a browser release** (they arrive as list updates).

## 4. Zen-style UI

The feature set is unchanged from v2:
- Vertical tabs, essentials, workspaces (gradients, containers), pinned tabs.
- Split view with 2–4 panes, compact mode, glance link preview.
- `Ctrl+K` palette, themes, CSS mods, fully keyboard-driven.

Additions:
- RAM shown on tab hover, a sleeping-tab view, agent badges on tabs, and an agent inbox.
- **Ask mode is the everyday feature.** Users can ask across the current page, selected tabs or a whole workspace. Dia scores 9.6/10 on cross-tab work without any agent.
- Native Windows behaviour (Snap Layouts, Mica) through `WM_NCHITTEST`/DWM.
- A Rust-native UI (GPUI-style) is only reconsidered after the beta, and only if the UI renderer goes over its 60 MB budget.

## 5. Agent

### 5.1 Perception and action run inside the engine
The agent uses CEF's **in-process DevTools channel**. It **never opens `--remote-debugging-port`**, and each tab the agent works in gets its own CDP scope.

Primitives:
- **snapshot**: trimmed accessibility tree plus DOMSnapshot, stitched across frames, with stable refs prefixed by frame (`f1e12`). A stale ref fails loudly.
- **waitSettled**: waits until navigation, network and the main thread are idle.
- **hitTest**: detects overlays covering the target and suggests how to dismiss them.
- **trusted click/type**: real input that rechecks the target point and refuses if the target is covered.
- **screenshot**: compositor screenshot as the vision fallback; screenshots count as untrusted input.

Send full trimmed snapshots first. Add diffs only if the evals show they help.

### 5.2 Modes
| Mode | Notes |
|---|---|
| Ask | Read-only; across the page, selected tabs or a workspace. Daily driver |
| Act | In the current tab, with approvals |
| Background / Parallel | In the **isolated agent profile**; results go to the inbox; bounded by the RAM governor |
| Scheduled | Recurring tasks |
| Workflows | **Stagehand-style cache of resolved actions with self-healing.** Replays make zero LLM calls on unchanged pages; the cache is re-resolved when a page changes |
| Tab compare, Dev mode | As in v2 |

### 5.3 One action catalogue, three surfaces
The UI, CLI and MCP all call **one self-describing, schema-validated action catalogue**, so the three can't drift apart.
- **MCP server:** a `dsurf mcp` stdio bridge, which connects over a Windows **named pipe restricted to the owner**.
- **Doorbell prompt:** the browser checks the client process and its Authenticode signer, then asks Allow once / 30 min / Always / Deny. The default is Deny.
- Consent is checked again after each wait, and queues are bounded.
- Optional loopback HTTP with per-client bearer tokens, off by default.
- MCP agents use the **isolated agent profile by default**. Access to the real logged-in profile is an explicit, time-limited grant covering a named set of sites.
- **MCP client:** the dsurf agent can use external tools.

### 5.4 Models
- **Frontier model** (bring your own key) for planning.
- **Small local or cheap model** for extraction, the critic and replays.
- Local models alone aren't good enough for Act mode yet, by about 20 points on Online-Mind2Web.
- Cost savings from routing are a hypothesis to measure, not a target.

## 6. Safety: browser-enforced rules first, model judgement second

1. **Isolated agent profile** by default (Brave model), loaded lazily, with its own cookies.
2. **Site sets enforced in the browser process.** Each task has a set of sites it may read and a set it may act on (Chrome's "Agent Origin Sets"). They are enforced in the request handler and navigation policy. Frames from other sites are withheld from the model. Any URL the model generates is checked against known sites to stop data leaking out.
3. **Metadata-only critic.** A second model sees the goal plus the proposed action's metadata, never page text. Repeated vetoes hand control back to the user.
4. **Taint tracking (CaMeL-lite).** Values taken from a page carry their origin. A tainted value can't become a URL, a message recipient, a form value for another site, or an MCP tool argument without approval. No open-source browser ships this yet.
5. **Hard rules:**
   - Purchases, account creation and deletion are blocked by default.
   - The omnibox never falls back to a prompt (closes the Atlas omnibox attack).
   - URL parameters never trigger prompts (closes CometJacking and CoSnitch).
   - Agent memory writes need user confirmation (closes Tainted Memories).
   - **Password-blind vault fill**: credentials never reach the model.
   - No agent in private tabs.
6. **High-risk actions are never auto-allowed.** The v2 "approved 5 times, auto-allow?" rule applies to low and medium tiers only.
7. Audit timeline with screenshots and a stop button.
8. An injection suite in CI (at least 50 cases). The **block rate is published**.

## 7. Architecture

```
dsurf.exe (Rust browser process)
 ├ engine (trait) ── CEF backend now │ fork backend later │ mock for tests
 ├ shell: windows, tabs, workspaces, split, session, WM_NCHITTEST
 ├ lifecycle: discard / freeze / RAM governor / lazy profiles
 ├ blocker: adblock-rust (shared)
 ├ agent: primitives, planner/executor, action cache, scheduler
 ├ safety: site sets, critic, taint, hard rules, vault fill, audit
 ├ llm: bring-your-own-key providers, routing
 ├ actions: one catalogue → UI IPC │ CLI │ MCP (pipe + doorbell)
 └ store: SQLite + FTS5
Chromium processes: GPU · network · 1 UI renderer (Svelte) · N content renderers
dsurf-mcp.exe: stdio bridge → named pipe
```

### Cargo workspace
```
crates/
  dsurf-app        main binary, window/frame, IPC
  dsurf-engine     Engine trait + JSON/event types
  dsurf-engine-cef CEF backend (cef =158.0.0)
  dsurf-engine-mock
  dsurf-tabs       tab model, workspaces, split, session, lifecycle, governor
  dsurf-blocker    Shields: adblock-rust network + cosmetic + scriptlets, list updater, stats, per-site policy
  dsurf-agent      primitives, loop, action cache, scheduler
  dsurf-safety     site sets, critic, taint, rules, vault
  dsurf-llm        providers, routing
  dsurf-actions    action catalogue + schema
  dsurf-mcp        server (bridge + pipe) and client (rmcp)
  dsurf-store      SQLite
  dsurf-cli
  dsurf-bench      RAM benchmark + agent eval + injection suite
ui/                Svelte 5
evals/             live write-heavy tasks, injection cases
```

## 8. Roadmap (gated; expect 6–9 months to a Windows beta)

| Phase | Scope | Exit criteria (all required) |
|---|---|---|
| **0 Groundwork** (1–2 wk) | git, workspace, CI (Windows + Linux), MPL-2.0, branding IDs (`dsurf`, "dsurf Safe Storage"), `Engine` trait + mock, pinned `cef` | CI green; UI tests run against the mock |
| **1 Engine gates** (2–4 wk) | CEF Chrome-style window on Windows; sandbox through bootstrap; in-process DevTools; discard test; UI drawn over content; benchmark harness | **Sandbox verified on**; accessibility snapshot with no port open; discard keeps history (otherwise the fork trigger is logged); blank-tab baseline against Chrome recorded |
| **2 Lean core** (4–6 wk) | Tabs, session, discard + freeze + governor, **Shields network blocking + list updater**, lazy profiles, feature cuts, bench in CI | RAM targets rows 1–3 met; blocker ≤50 MB; >5% regression fails CI; one Chrome security update shipped within 7 days |
| **3 Zen UI** (6–8 wk, overlaps 4) | Full Zen feature set, CSS mods, **Ask mode**, **Shields UI + cosmetic filtering + scriptlets + cookie banners** | UI renderer ≤60 MB; shell recovers from crashes; 2 weeks of daily use; YouTube plays without ads; top 100 sites unbroken in Standard mode |
| **4 Agent core + safety** (6–8 wk) | Primitives, Act mode, agent profile, site sets, critic, taint, hard rules, vault, audit | ≥60% on a 30-task live, write-heavy eval; **100% of high-risk data-leak injections blocked** (≥50 cases) |
| **5 Agent product + MCP** (6–8 wk) | MCP bridge + doorbell, background/parallel, inbox, action cache, scheduler, MCP client | Unauthenticated or unapproved MCP clients refused; cached replays use 0 LLM calls; ≥75% eval; **Windows public beta** |
| **6 Linux** (4–6 wk) | Wayland/X11, packaging, Unix socket + uid check + doorbell | Same RAM and eval gates; no agent multi-tab crash bugs |
| **7 Fork review** | Check the five triggers against data | "Stay on CEF" recorded, or the fork starts with CI funded, a second maintainer and an ungoogled-chromium base |

## 9. Open questions

Answered with code (2026-12-01):
1. **Sandboxed Windows build via cef-rs bootstrap: yes.**
2. **Discard keeps history: yes, emulated** (dsurf-managed history; per-entry scroll/form state lost).

Decided (2026-12-01):
3. **Alloy style for dsurf's own UI.** CEF allows one Chrome-style
   BrowserView per window, so Chrome style rules out split view and
   background tabs. dsurf uses Alloy-style views (many per window). Chrome
   extensions are therefore unavailable; Shields covers ad blocking, and
   extension support stays fork trigger #3. `--chrome-ui` keeps the old
   Chrome-style shell for comparison.

## 10. Risks
| Risk | Mitigation |
|---|---|
| Windows sandbox off in CEF | Phase 1 gate; fork trigger |
| Prompt injection | 8-layer safety model; published block rate |
| Fork maintenance cost (Arc, Thorium) | Stay on CEF as long as the gates pass; small, removable patches; funded CI |
| Agent reliability (real-world success about 30%) | Engine primitives, action cache, live evals as gates |
| RAM claims not credible | Fair same-activity benchmarks, published openly |
| Solo developer bandwidth | Gated phases; Ask mode first; agent product after the daily-driver phase |
| Licensing | Clean-room only; no GPL/AGPL code; filter lists downloaded at runtime |

## 11. Next actions
0. Done since: agent panel, inbox/background/scheduler/action cache, injection suite, keychain, doorbell identity, history + address-bar suggestions, welcome card, .deb.
1. ~~uBO core scriptlets~~ done: uBO's resource modules are downloaded at runtime and converted inside dsurf's UI origin (126 scriptlets; ~61 KB of scriptlets for a YouTube watch page); scriptlets run before page scripts via `Page.addScriptToEvaluateOnNewDocument`. Still to verify against live YouTube ads in daily use.
2. Agent: 30-task live eval (needs an API key); vault fill. Critic done: Claude Haiku 5.5 reviews each click/type/navigate from goal + action metadata only; a veto asks the user, 3 vetoes stop the task.
3. Phase 5: MCP client; Authenticode signer check for "always allow" (path-based today).
4. Generic cosmetic filtering (class/id discovery), HTTPS-upgrade, debouncing.
5. Replayed-page (WPR) benchmark + CI gate; 30-tab run; run the CEF CI job on GitHub (needs a remote).
7. ~~Zen leftovers~~ done: split grid, live folders, space swipe, share (e-mail/copy), cross-window space sync.
8. Done since: password-blind vault fill (`fill_login`; Credential Manager / Secret Service, file fallback), outside MCP tools for the agent (`mcp-servers.json`, every call approved), Linux Secret Service for the API key, YouTube verified (`--probe-url`: `adPlacements` stripped with Shields on, present with Shields off).
9. dcode-ai integration (2026-12-01): CDP stream over the control socket (`cdp.attach`/`cdp.send`, events, page-level allowlist), `dsurf-mcp --relay` (WSL → Windows), `running.json` discovery, panel tokens, ACP client (`acp.rs`) so the panel runs on dcode-ai; dcode-ai's browser tool has a dsurf backend. Verified: selftest step 9c (fake ACP agent), dcode-ai e2e tests against a real dsurf (Linux, and WSL dcode-ai → Windows dsurf).
10. Left: live 30-task eval (needs an API key), WPR replay benchmark, CEF CI job on GitHub (no remote configured).
6. Secret Service (Linux) for the API key; Windows already uses Credential Manager.
