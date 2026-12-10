# Ship on CEF, Design for the Fork

dsurf should start on CEF through cef-rs, but treat it as a stepping stone and build the agent surface, the safety layer and the engine boundary so that moving to a thin ungoogled-chromium fork later only means swapping a backend. The fork should be triggered by named failures, not adopted up front. The evidence points both ways. Ardia, the closest prior art, dropped CEF because it "takes things out of Chrome" that it then had to put back, and it now runs a ~3,200-line host layer inside real Chrome ([Ardia spike doc](https://github.com/ardia-browser/ardia/blob/main/docs/ardiacore-spike.md)). Fork maintenance, though, is what kills small browsers. Arc is shutting down on Dec 22, 2026, citing the continuous work of keeping a browser secure ([AI Agents Watch](https://aiagentswatch.com/posts/best-agentic-browsers-2026/)). Thorium reportedly sits on Chromium 138 ([browsers.to](https://browsers.to/articles/best-chromium-browsers)), and a Chromium build takes 2.5–5 hours on hardware dsurf's 9 GB WSL box does not have ([Ardia engine-build](https://github.com/ardia-browser/ardia/blob/main/docs/engine-build.md)). The biggest gap in the market is open source plus bring-your-own-key, MCP-native, an isolated agent profile by default, Linux and low RAM. No commercial product offers more than one or two of these ([No Hacks](https://nohacks.co/blog/agentic-browser-landscape-2026)). That niche is real, and it does not need a fork to reach. RAM expectations need a correction: even a carefully tuned fork does not beat Chrome per tab. Ardia measured 290 MB vs Chrome's 370 MB with one tab, but **lost to Chrome at 10 and 20 tabs** ([Ardia perf](https://github.com/ardia-browser/ardia/blob/main/docs/perf/vs-browsers.md)). dsurf's RAM win must come from killing idle renderers, blocking ads and loading profiles lazily, not from engine magic. The plan v2 targets for cold start and 30 tabs are too aggressive. Two hard gates come first: the Windows renderer sandbox must be on, and the MCP endpoint must require authentication. No public build ships without both.

## Four market shifts in 2026 reshape what dsurf should be

The standalone AI browser category consolidated hard in 2026.

- **Atlas is gone.** OpenAI shut ChatGPT Atlas down on Aug 9, 2026 after less than a year, moving its features into the ChatGPT desktop app and a Chrome extension ([TechRadar](https://www.techradar.com/pro/openai-shuts-down-its-atlas-browser-after-not-even-a-year)).
- **Arc is closing.** The Browser Company stops Arc on Dec 22, 2026 to focus on Dia. Dia itself "does not click through tasks" and is an assistant, not an agent ([AI Agents Watch](https://aiagentswatch.com/posts/best-agentic-browsers-2026/)).
- **Incumbents absorbed agents.** Chrome auto browse (US, AI Pro/Ultra, 20 tasks/day on Pro), Edge "Browse with Copilot" (US, M365 Premium) and Brave AI browsing (flag-gated, isolated profile) all folded agents into existing browsers ([Edge blog](https://blogs.windows.com/msedgedev/2026/05/13/new-updates-to-edge-across-desktop-and-mobile/); [Brave](https://brave.com/blog/ai-browsing/)).
- **The labs moved to agent-owned environments.** Anthropic's Cowork browser and Claude Duet, OpenAI's dots and Meta's Muse all run agents away from the user's own browser ([No Hacks](https://nohacks.co/blog/agentic-browser-landscape-2026)).

What users reward is telling. In an August 2026 test, Dia scored **8.6/10 overall and 9.6 on cross-tab work with no agent at all**, against Comet's 9.0 ([AI Agents Watch](https://aiagentswatch.com/posts/best-agentic-browsers-2026/)). Fellou (5.7) and Genspark (5.0) were penalized for unreliability and confusing credits, and Genspark for running a Chromium about 15 versions old ([fast.io](https://fast.io/resources/best-ai-browsers-2026/)). Agentic traffic is still about **0.2% of non-bot visits** ([No Hacks](https://nohacks.co/blog/agentic-browser-landscape-2026)). For dsurf, "Ask" (cross-tab synthesis over local context) is the daily-use feature, and "Act" is the differentiator. Product effort should be weighted accordingly.

### Commercial AI browsers, November 2026

| Product | Status / engine | Where the agent runs | Platforms | Price for agent | Safety design | Lesson for dsurf |
|---|---|---|---|---|---|---|
| ChatGPT Atlas | **Shut down Aug 9, 2026**; Chromium | User's logged-in browser | macOS only | Plus/Pro | Hit by repeated injections, including zero-click "Grand Theft Atlas", unpatched at shutdown | A standalone AI browser can die fast; plan data export from day one ([Wikipedia](https://en.wikipedia.org/wiki/ChatGPT_Atlas); [No Hacks](https://nohacks.co/blog/agentic-browser-landscape-2026)) |
| Perplexity Comet | Active; Chromium | User's session | Mac, Win, iOS, Android; **no Linux** | Pro $20 / Max $200 | Stops at payment | Best-rated overall, but hit by CometJacking and PleaseFix ([AI Agents Watch](https://aiagentswatch.com/posts/best-agentic-browsers-2026/); [CSA](https://labs.cloudsecurityalliance.org/research/csa-research-note-pleasefix-agentic-browser-exploits-2026032/)) |
| Dia (Atlassian) | Active; Chromium | Assist only | Mac, Win 11 | $10 / $100 | No autonomous clicking | Ask mode alone wins users ([AI Agents Watch](https://aiagentswatch.com/posts/best-agentic-browsers-2026/)) |
| Arc | **Ends Dec 22, 2026** | n/a | Mac, Win | n/a | n/a | Fork security upkeep was cited as the reason ([AI Agents Watch](https://aiagentswatch.com/posts/best-agentic-browsers-2026/)) |
| Opera Neon | Active; Chromium | User's session; **MCP connector** | Desktop | BYO agent via MCP **free** since Aug 14, 2026; $19.90 for built-in agents | Authenticated MCP URL; permission by default | Closest analogue to dsurf's MCP server, but closed and needs an account ([9to5Mac](https://9to5mac.com/2026/03/31/opera-neon-doubles-down-on-agentic-browsing-with-mcp-support/); [toolchase](https://toolchase.com/tool/opera-neon/)) |
| Chrome auto browse | Active | User's session | Desktop, US | AI Pro/Ultra | **Metadata-only User Alignment Critic**, origin scoping, confirmations | Best published safety architecture ([Google](https://blog.google/security/architecting-security-for-agentic/)) |
| Edge Browse with Copilot | Active (Copilot Mode retired May 13, 2026) | User's session, screenshots | Desktop, US | M365 Premium | AI query log, one-toggle disable | Screenshot-of-session agents raise privacy concerns ([WindowsForum](https://windowsforum.com/news/edge-browse-with-copilot-session-access-screenshot-privacy-and-prompt-injection-risks.452289/)) |
| Brave AI browsing | Flag in all channels (~May 2026) | **Isolated agent profile** | Desktop | Leo Premium $14.99 | No main-profile cookies, no internal or non-HTTPS pages, alignment model | The isolated profile is the right default ([Brave support](https://support.brave.app/hc/en-us/articles/41240379376909)) |
| Claude in Chrome | GA Aug 26, 2026 (extension) | User's Chrome | Any Chromium | Paid | Classifier in auto mode; **purchases, account creation, deletions hard-blocked** | Hard-blocked action classes ([AI Agents Watch](https://aiagentswatch.com/posts/best-agentic-browsers-2026/)) |
| Sigma | Active | Local "Eclipse" LLM plus cloud | Win, Mac, **Linux**, mobile | Free | Claims E2E encryption, disputed by LayerX | The only Linux AI browser in the survey ([SiliconANGLE](https://siliconangle.com/2025/12/22/sigma-launches-privacy-focused-ai-native-browser-local-llm/); [LayerX](https://layerxsecurity.com/generative-ai/sigma-ai-risks-and-vulnerabilities/)) |
| Genspark | Active | On-device open-weight models | Desktop | Credits | n/a | Chromium ~15 versions behind is a reputational liability ([fast.io](https://fast.io/resources/best-ai-browsers-2026/)) |
| Fellou | Active | Review-before-run plans | Desktop (listings conflict) | ~$19 | Plan editing | Plan review is liked; reliability is not ([10tools](https://10tools.online/tool/fellou/)) |

Security is the category's open wound. Every major agentic browser has been publicly hijacked by prompt injection:

- **CometJacking**: URL parameters made Comet exfiltrate email ([BleepingComputer](https://www.bleepingcomputer.com/news/security/commetjacking-attack-tricks-comet-browser-into-stealing-emails/amp/)).
- **CoSnitch** (CVE-2026-24301): the same class of bug in Copilot ([No Hacks](https://nohacks.co/blog/agentic-browser-landscape-2026)).
- **Atlas omnibox injection**: malformed URLs were treated as trusted prompts ([The Hacker News](https://thehackernews.com/2025/10/chatgpt-atlas-browser-can-be-tricked-by.html)).
- **"Tainted Memories"**: CSRF wrote persistent instructions into ChatGPT memory ([CSO Online](https://www.csoonline.com/article/4080144/atlas-browser-exploit-lets-attackers-hijack-chatgpt-memory.html)).
- **Near-invisible screenshot injections** against vision agents ([Brave](https://brave.com/blog/unseeable-prompt-injections/)).
- A University of Washington study found **4 of 7 agentic browsers allowed same-origin-policy bypass** ([No Hacks](https://nohacks.co/blog/agentic-browser-landscape-2026)).
- Gartner told CISOs to block AI browsers for now ([The Register](https://www.theregister.com/2025/12/08/gartner_recommends_ai_browser_ban)).

The defenses that survive scrutiny are architectural rather than model-based: an isolated profile, a critic that never sees web content, hard-blocked action classes, and refusing ambiguous input. An open-source browser can make all four auditable, and auditability is a selling point the commercial products cannot match.

## Rust shells prove CEF is viable but leave Windows hardening unsolved

There is still no high-traction Rust Chromium browser. The useful prior art is small and specific.

- **cef-rs is healthy.** The `cef` crate was at 158.0.0+158.0.6 on Nov 27, 2026, with releases every few days, x86_64 and ARM64 on all three OSes, and MIT/Apache-2.0 licensing ([cef-rs](https://github.com/tauri-apps/cef-rs); [releases](https://github.com/tauri-apps/cef-rs/releases)).
- **Riptide shows a solo developer can do it.** It is a GPL Rust browser on cef-rs that ships tabs, splits, MV3 extensions and ad blocking ([Riptide](https://github.com/joshzcold/riptide)).
- **Tauri's CEF runtime documents the hard caveat:** "**Windows sandbox is currently off regardless of policy**", because Chromium M138+ requires Chromium's own toolchain for the sandbox broker. The same docs say CEF bundles are hundreds of MB larger than wry and use more memory ([Tauri v3 CEF](https://v3.tauri.app/develop/cef/)).
- **cef-rs has a possible route around it.** Its `bundle-cef-app` tool produces "a Windows manifest and a renamed `bootstrap.exe` with the `sandbox` feature" ([cef-rs](https://github.com/tauri-apps/cef-rs)). That is the route to a sandboxed Windows build. The notes could not confirm it works end to end, so it becomes dsurf's first hard gate. An AI agent browser that loads hostile pages with the renderer sandbox off is not shippable.

### Rust browsers, shells and libraries

| Project | Engine | State, Nov 2026 | License | Windows | Verdict for dsurf |
|---|---|---|---|---|---|
| Servo / servoshell | Servo (Rust) | 0.8.0 (Nov 9); on crates.io since Apr 2026; CSS Grid default only from ~Oct; ~$8k/month donations | MPL-2.0 | Yes | Watch only; possible future "reader" engine ([servo.org](https://servo.org/blog/2026/11/25/october-in-servo/)) |
| Verso | Servo | **Archived 2025-10-08** for lack of manpower and funding | Apache/MIT | n/a | Warns against immature engines ([youngju.dev](https://www.youngju.dev/blog/2026-07-17-servo-embedding-crates-io-verso-archived.en)) |
| Ladybird | Own engine, porting to Rust | First alpha Nov 23, 2026; no Windows build | BSD-2 | No | Irrelevant as a base ([Phoronix](https://www.phoronix.com/news/Ladybird-Browser-Alpha)) |
| cef-rs (`cef` crate) | CEF/Chromium | 158.0.0, releases every few days | MIT/Apache-2.0 | Yes (sandbox via bootstrap unverified) | **Phase 1 engine** ([cef-rs](https://github.com/tauri-apps/cef-rs)) |
| tauri-runtime-cef | CEF | 3.0 alpha; Chrome or Alloy style per browser | MIT/Apache-2.0 | Sandbox off | Too app-oriented; use raw cef-rs ([Tauri](https://v3.tauri.app/develop/cef/)) |
| Riptide | cef-rs | Daily-usable; Windows only checked in CI | **GPL-3.0+** | CI only | Study, don't copy ([Riptide](https://github.com/joshzcold/riptide)) |
| Ardia GPUI app | Ardia's own Chromium build, through a C ABI | Mac nightly; 112k lines of Rust | Apache-2.0 own files; GPL-3 as distributed | Not shipped (Windows uses WebUI) | Best reference for the Rust engine boundary ([Ardia releasing](https://github.com/ardia-browser/ardia/blob/main/docs/releasing.md)) |
| WebView2 / wry | System Edge runtime | Mature | MIT/Apache | Windows only (WebKit elsewhere) | Breaks the "Chromium everywhere" requirement ([MS Learn](https://learn.microsoft.com/microsoft-edge/webview2/concepts/performance)) |
| chromiumoxide | CDP client | 0.9.1, ~681k downloads/month | MIT/Apache | Yes | Reuse the generated CDP types over in-process DevTools messages ([lib.rs](https://lib.rs/crates/chromiumoxide)) |
| adblock (Brave) | Rust | 0.12.x; FlatBuffers rewrite | MPL-2.0 | Yes | Adopt ([lib.rs](https://lib.rs/crates/adblock)) |
| rmcp | MCP SDK | 3.x, targets the 2026-07-28 spec, OAuth support | — | Yes | Adopt for the MCP server and client ([docs.rs](https://docs.rs/crate/rmcp/3.10.0)) |

## Ardia is the template, and its CEF exit is the warning

Ardia (created June 2026, about 3,400 stars, releases every 2–6 days) has already walked most of dsurf's path. Its main contributors are two people plus heavy orchestration of AI coding agents ([GitHub API](https://api.github.com/repos/ardia-browser/ardia); [AGENTS.md](https://github.com/ardia-browser/ardia/blob/main/AGENTS.md)). Four of its decisions matter most for dsurf.

**It left CEF for a thin layer inside Chrome.** Its 2026-10-01 spike found that ArdiaCore, its own ~3,200 lines, ran two profiles in one window, Chrome autofill and passkeys, docked DevTools and MV3 extensions. CEF had stripped those Chrome pieces and added CHECKs that assume a `BrowserView`. CEF left the tree at 0.2.31, and the migration happened **behind an unchanged JS API** ([spike](https://github.com/ardia-browser/ardia/blob/main/docs/ardiacore-spike.md); [engine-build](https://github.com/ardia-browser/ardia/blob/main/docs/engine-build.md)). That last detail is the key lesson: put a stable engine boundary in front of CEF and the later switch becomes a backend change. Its Rust `BrowserEngine` trait is a ready-made checklist for that boundary. It covers lazy and idle-unloaded profiles, `sleep_if_hidden`/`wake_if_sleeping`, `adopt_tab`, native view handles and a `MockBrowserEngine` for UI tests. Chrome services sit behind a versioned C-ABI vtable (`version`, `size`, an event sink, and JSON calls and replies) loaded with `libloading` ([lib.rs](https://github.com/ardia-browser/ardia/blob/main/crates/ardia-engine/src/lib.rs); [abi.rs](https://github.com/ardia-browser/ardia/blob/main/crates/ardia-engine/src/abi.rs)).

**It runs agent primitives inside the browser, not over an external debugging port.** Ardia runs a set of agent primitives in the browser process ([control-socket](https://github.com/ardia-browser/ardia/blob/main/docs/control-socket.md)):

- `tabs.snapshot` stitches `Accessibility.getFullAXTree` and `DOMSnapshot.captureSnapshot` across up to 24 frames, with refs that stay stable across snapshots, re-bind, and are invalidated on navigation.
- `tabs.waitSettled` waits for navigation, network quiet and main-thread idle.
- `tabs.hitTest` reports covering overlays and suggests a dismiss button.
- `tabs.click` sends trusted input, refuses when the target is covered, and re-checks the point before pressing.
- Screenshots are copied from the compositor, so they work on hidden tabs.
- Each tab gets its own CDP session with no `Target.createTarget`, and private tabs are refused.

This set is exactly the agent tool layer dsurf needs, and it closely matches what the frameworks converged on.

**Its control channel shows how to secure local control.** The control socket is off by default and restricted to the owner's uid. On macOS it checks the calling program's code signature and shows a "doorbell" prompt (Allow Once / 30 min / Always / Don't Allow, defaulting to Don't). It re-checks consent after every `await`, keeps bounded queues with drop counters, and never returns passwords or card numbers. Its method catalogue describes itself and is validated against a schema, and the UI, CLI and plugins call the same store actions ([automation](https://github.com/ardia-browser/ardia/blob/main/docs/automation.md); [control-socket](https://github.com/ardia-browser/ardia/blob/main/docs/control-socket.md)). **Windows has no doorbell yet**, so dsurf can lead there.

**It is honest about the limits of UI and RAM work.** Ardia has run three UI runtimes: React Native on macOS, WebUI on Linux and Windows, and GPUI. It built a React Native Windows app and deleted it (#4143). Windows now ships as Chromium serving the UI from `chrome://ardia/` ([windows.md](https://github.com/ardia-browser/ardia/blob/main/docs/windows.md)). Its open crash issues cluster around those seams: a Hermes crash on Windows, use-after-free bugs on Linux Wayland, and a crash when an agent opened about 14 tabs ([issues](https://github.com/ardia-browser/ardia/issues)). On memory, Ardia retired its own timed sleep sweep in favor of Chrome's Memory Saver plus a loaded-tab budget, and its benchmarks show the base-footprint win disappearing as tabs grow ([dia-feature-parity](https://github.com/ardia-browser/ardia/blob/main/docs/dia-feature-parity.md)):

| Measure (Mac, 2026-10-16) | Ardia 0.2.37 | Helium | Chrome 155 | Dia |
|---|---|---|---|---|
| 1 tab | **290 MB** | 375 MB | 370 MB | 480 MB |
| 10 tabs | 763 MB | 776 MB | **692 MB** | 1273 MB |
| 20 tabs | 1183 MB | 1125 MB | **919 MB** | — |

Source: [Ardia perf/vs-browsers](https://github.com/ardia-browser/ardia/blob/main/docs/perf/vs-browsers.md).

Ardia also has **no Widevine**, because Google licenses the CDM and VMP signing and Ardia has neither ([dia-feature-parity](https://github.com/ardia-browser/ardia/blob/main/docs/dia-feature-parity.md)). dsurf will hit the same wall on Windows.

### Open-source agent browsers and frameworks

| Project | License | Perception | Control path | Security posture | Lesson |
|---|---|---|---|---|---|
| BrowserOS / neo | **AGPL-3.0** | "Short text rather than screenshots" | Local MCP endpoint at 127.0.0.1; TypeScript/Rust agent outside C++ | Login handed to the human | Thin C++ patches, agent as a separate process; local LLMs "not yet powerful enough for Agent Mode" ([GitHub](https://github.com/browseros-ai/BrowserOS); [docs](https://docs.browseros.com/features/local-models)) |
| Ardia | GPL-3 as distributed; Apache-2.0 own files | AX tree + DOMSnapshot, stable refs | In-engine CDP per tab; local socket | Off by default, uid check, Mac doorbell | Copy the API shape ([control-socket](https://github.com/ardia-browser/ardia/blob/main/docs/control-socket.md)) |
| browser-use | MIT | Indexed elements; AX ids in "ultrafast" mode | **Raw CDP** (dropped Playwright, v0.6.0) | Domain lists, "a guard … not a sandbox"; **unauthenticated CDP port** | CDP-direct; don't expose unauthenticated ports ([GitHub](https://github.com/browser-use/browser-use); [changelog](https://browser-use.com/changelog/19-8-2025)) |
| Stagehand v3 | MIT | Hybrid AX-tree trimming | CDP-native (~44% faster, vendor claim) | — | **Cached actions + self-heal** ([act docs](https://docs.stagehand.dev/v3/references/act); [Browserbase](https://browserbase.com/blog/stagehand-playwright-evolution-browser-automation)) |
| Playwright MCP | Apache-2.0 | AX snapshot, refs `e5`/`f1e12` | Playwright | — | Stale refs fail loudly ([docs](https://playwright.dev/mcp/snapshots)) |
| Chrome DevTools MCP | Apache-2.0 | Snapshot + DevTools data | Puppeteer, auto-wait | Telemetry on by default | `--slim` tool set saves schema tokens ([GitHub](https://github.com/ChromeDevTools/chrome-devtools-mcp)) |
| Nanobrowser | Apache-2.0 | Element IDs, optional vision | `chrome.debugger` | **Ask mode by default**, per-site Allow/Ask/Block | Actionability checks: visible, stable, enabled, not occluded ([GitHub](https://github.com/nanobrowser/nanobrowser)) |
| Skyvern / Magnitude / ABP | AGPL / Apache / — | Vision-first / pixels / frozen state between steps | — | — | ABP's freeze-between-steps idea ([survey](https://michaellivs.com/blog/state-of-browser-use-2026/)) |

Benchmarks say the gap between demos and reality remains wide. WebVoyager is saturated at 99%. Online-Mind2Web tops out at self-graded vendor scores in the 90s. A 27B open model (Wuying-Browser-Agent) reaches 66.7% there ([Steel leaderboard](https://leaderboard.steel.dev/results/)). Meanwhile, "An Illusion of Progress?" found about 30% completion on real tasks, and ClawBench's best model managed 33.3% on live write tasks ([survey](https://michaellivs.com/blog/state-of-browser-use-2026/)). dsurf's eval gates should therefore use its own live, write-heavy tasks, not WebVoyager.

## Chromium forks survive on patch discipline and CI budget, not headcount

### Chromium forks relevant to dsurf

| Fork | Base | Chromium, late 2026 | License | Team | Patch management | Lesson |
|---|---|---|---|---|---|---|
| Ardia | Helium → ungoogled | **158** (Nov 24) | GPL-3 as distributed | 2 core + AI agents | 135 patches + 4 layers; no-fuzz; byte-for-byte `check`; "removable when" note per patch; content-hashed prebuilt engines; Windows cross-built from Linux on 32-vCPU CI | Best tooling to copy (ideas only) ([engine-build](https://github.com/ardia-browser/ardia/blob/main/docs/engine-build.md); [engine-ci](https://github.com/ardia-browser/ardia/blob/main/docs/engine-ci.md)) |
| Helium | ungoogled | 158.0.8127.36 | **GPL-3.0** own code; BSD-3 imported ungoogled code | Small; beta | Vendor-sorted patches | Not a base for MPL ([GitHub](https://github.com/imputnet/helium); [Releasebot](https://releasebot.io/updates/imputnet/helium)) |
| BrowserOS | ungoogled | 151 per README | **AGPL-3.0** | Funded startup | File-mirrored patches + `.features.yaml` registry | Per-feature patch registry ([packages/browseros](https://github.com/browseros-ai/BrowserOS/tree/main/packages/browseros)) |
| ungoogled-chromium | Chromium | Tracks stable | BSD-3 (per Helium's notice) | Community | Patch queue + domain substitution | **The fork base for dsurf** ([browsers.to](https://browsers.to/articles/best-chromium-browsers)) |
| Thorium | Chromium + Cromite/ungoogled patches | Reportedly **138** | BSD-3 | **One maintainer** | PATCHES.md | Solo-fork lag ([PATCHES.md](https://github.com/Alex313031/Thorium/blob/main/docs/PATCHES.md); [browsers.to](https://browsers.to/articles/best-chromium-browsers)) |
| Cromite | Chromium | — | GPL-3 | Small | 100+ privacy patches traded between forks | Patch ecosystem ([Supermium #1752](https://github.com/win32ss/supermium/issues/1752)) |
| Supermium | Chromium | — | — | Small | Keeps MV2, legacy Windows | Niche positioning ([browsers.to](https://browsers.to/articles/best-chromium-browsers)) |

The pattern is clear. A fork with a tiny patch surface, strict no-fuzz patch tooling, prebuilt engines and a large incremental CI box can stay on current Chromium with two people: Ardia moved through three Chromium milestones in a month. A fork without those things stalls, as Thorium shows. Ardia's numbers set the cost:

- About 40 minutes and 30 GB to sync.
- About 2.5 hours for a first official build.
- 52–85 GB of disk per Windows tree.
- A 32-vCPU CI runner with sticky disks.
- ARM64 Windows that cannot be cross-built from x86.

Sources: [engine-build](https://github.com/ardia-browser/ardia/blob/main/docs/engine-build.md); [engine-build-windows](https://github.com/ardia-browser/ardia/blob/main/docs/engine-build-windows.md). dsurf's current machine (WSL, 8 cores, 9 GB) cannot do any of this. A fork is therefore a funding and CI decision before it is an engineering one.

## RAM wins come from fewer live renderers, not a lighter engine

The research rules out the idea that a fork or a Rust shell makes Chromium itself lighter:

- **Renderers dominate memory**, and V8 is 40–60% of a renderer ([V8 blog](https://v8.dev/blog/pointer-compression)).
- **Pointer compression and PartitionAlloc are already on** in official builds.
- **Site isolation costs roughly 10–13%** (a 2018 figure) and should stay on ([Chromium](https://chromium.org/Home/chromium-security/site-isolation)).
- **Claimed miracles collapse.** Thorium's "87% less" relies on per-process numbers ([WindowsReport](https://windowsreport.com/thorium-browser-vs-chrome/)), and the Zen comparison counted only the main process ([jitbit](https://www.jitbit.com/alexblog/zen-review-benchmark/)).

What does work, with evidence, is in the table below.

| Technique | Evidence | Available in CEF? | dsurf decision |
|---|---|---|---|
| Discard idle tabs (destroy renderer) | A discarded tab uses no renderer memory ([Page Lifecycle](https://developer.chrome.com/docs/web-platform/page-lifecycle-api)) | No evidence CEF exposes Chrome's discarding; must be emulated by closing and recreating the browser | **Core lever.** Phase 1 gate: does emulation keep back/forward history? |
| Freeze before discard | Edge: sleeping saves **83% per tab on average** and resumes without reload ([Edge blog](https://blogs.windows.com/msedgedev/2022/12/06/sleeping-tabs-edge-105-sleep-before-discarding/)) | `Page.setWebLifecycleState` via DevTools is plausible but unverified | Use it for CPU; **don't budget the 83%**, which is Edge's own implementation. Measure. |
| Chrome Memory Saver + loaded-tab budget | Ardia replaced its own sleeper with it; open edge cases remain (#1993, #2050) ([Ardia](https://github.com/ardia-browser/ardia/blob/main/docs/dia-feature-parity.md)) | Unknown in Chrome-style CEF | Test chrome://discards in Phase 1; adopt if present, otherwise hand-roll |
| Native ad/tracker blocking | Brave 860 MB vs Chrome 1516 MB on the same 4 tabs (−43%) ([Notebookcheck](https://www.notebookcheck.net/Checking-how-much-RAM-popular-Web-browsers-use.975889.0.html)) | Yes (request handler) | adblock-rust; one engine shared across profiles |
| Lean blocker itself | FlatBuffers rewrite: **−75%, ~45 MB saved** with default lists ([Brave](https://brave.com/privacy-updates/36-adblock-memory-reduction)) | Yes | Pin a post-1.85-era adblock version |
| Lazy and idle-unloaded profiles | 8 profiles: **1492 → 393 MiB** at 60 s idle ([Ardia](https://github.com/ardia-browser/ardia/blob/main/docs/dia-feature-parity.md)) | Yes (request contexts) | Workspaces with containers and the agent profile load lazily and unload when idle |
| One shared UI renderer | Ardia shares one shell renderer per profile; a crash blanks every window, so it auto-recovers up to 3×/min ([linux-port](https://github.com/ardia-browser/ardia/blob/main/docs/linux-port.md)) | Yes | Keep plan v2's single Svelte UI; add crash recovery |
| Same-site process reuse; spare renderer | Soft process limit with same-site reuse; spare renderer pre-created ([Process model](https://chromium.googlesource.com/chromium/src/+/main/docs/process_model_and_site_isolation.md)) | Via switches (names unverified) | Disable the spare renderer on low-RAM machines; never merge cross-site |
| Stop the 4 GB Gemini Nano download | `weights.bin` re-downloads unless flags or policy disable it ([Malwarebytes](https://www.malwarebytes.com/blog/news/2026/05/google-chromes-silent-4gb-ai-download-problem)) | Check if compiled in | Disable specific features; never disable component updates wholesale (CRLSets) |
| Reduce site isolation / single process | Single process loses the sandbox and crash survival ([Process model](https://chromium.googlesource.com/chromium/src/+/main/docs/process_model_and_site_isolation.md)) | Possible | **Never** for an agent browser |

Measurement must follow Chromium's own definitions. On Linux, sum PSS. On Windows, sum private working set or commit. Never sum working set or RSS, because shared pages get double counted, and Windows commits memory at allocation time ([Chromium key concepts](https://chromium.googlesource.com/chromium/src/+/main/docs/memory/key_concepts.md)). Comparisons against Chrome need a fair baseline. Chrome's default Memory Saver modes take hours to discard (Moderate 6 h, Balanced 4 h, Maximum 2 h, per Ardia's docs), so "dsurf vs Chrome after 15 minutes" mostly measures discard timing. Report it as such, alongside an equal-activity comparison.

Realistic targets follow from Ardia's numbers. A carefully tuned fork reached 290 MB at one tab on Mac, 22% below Chrome. A CEF build carries Chrome's full base, so plan v2's **≤220 MB cold start is not credible**. Per-tab cost is Chromium's, so the big numbers have to come from discarding and blocking.

| Scenario (Windows, private WS summed, WPR-replayed pages) | Plan v2 target | Revised hard target | Stretch | Basis |
|---|---|---|---|---|
| Cold start, 1 blank tab | ≤220 MB | **≤0.9× Chrome on the same machine (expect ~300 MB)** | ≤0.8× | Ardia 0.78× as a tuned fork |
| 10 tabs, 1 active, 15 min, discard on | ≤500 MB | **≤600 MB** | ≤500 MB | Base + 1 renderer; discarded tabs ~0 |
| 30 tabs, 3 active, 15 min | ≤900 MB | **≤1.1 GB** | ≤900 MB | Base + 3 renderers + browser-side tab state |
| Equal activity, no discards, ad-heavy set | not set | **≤0.75× Chrome** | ≤0.6× | Brave −43% from blocking |
| Equal activity, ad-free set | not set | **≤1.0× Chrome (parity)** | — | Per-tab cost is Chromium's |
| One background agent task | +≤150 MB | **+≤150 MB** (keep) | +≤100 MB | Lite mode blocks images, media and ads; discard on completion |

## The agent belongs in the engine, behind deterministic walls

dsurf should run its perception and action layer **inside the browser process**, using CEF's in-process DevTools message channel, and **never open `--remote-debugging-port`**. That copies Ardia's engine-side design and avoids the unauthenticated-port risk browser-use warns about ([browser-use](https://github.com/browser-use/browser-use)). The tool set should match what Ardia, Playwright MCP and Nanobrowser converged on:

- **Snapshot.** A trimmed AX tree plus DOMSnapshot stitched across frames, with refs that carry frame prefixes, stay stable, re-bind when possible, and fail loudly when stale ([Playwright MCP](https://playwright.dev/mcp/snapshots)).
- **Settle.** A `waitSettled` barrier on navigation, network quiet and main-thread idle.
- **Hit test.** Report covering overlays, with a dismiss suggestion.
- **Trusted click.** Real input that re-verifies the point and refuses when the target is occluded.
- **Screenshots.** Compositor screenshots as the vision fallback for canvas pages.
- **Per-tab scope.** Each agent tab gets its own CDP scope with no target creation.

On top of that sits a **resolved-action cache with self-heal** in Stagehand's style: replay without the LLM, and re-resolve and re-cache on failure ([Stagehand](https://docs.stagehand.dev/v3/best-practices/deterministic-agent)). This is what makes plan v2's "workflows replay without the LLM" real.

Snapshot diffs remain an unproven token optimization. No quantitative comparison was found, so ship full trimmed snapshots first and add diffs only if the eval shows a win.

**The MCP server needs authentication and a safer default than plan v2 gives it.** Use `rmcp` with OAuth ([docs.rs](https://docs.rs/crate/rmcp/3.10.0)), but make the primary transport a **stdio bridge binary** (`dsurf mcp`) that external agents launch. The bridge connects to the browser over a Windows **named pipe with an owner-only DACL**. The browser resolves the client process and its Authenticode signer, then shows an Ardia-style doorbell prompt (Allow Once / 30 min / Always / Deny, defaulting to Deny). Consent is re-checked after awaits, and queues are bounded. Loopback HTTP is optional, off by default, and uses per-client bearer tokens. Opera Neon proves the authenticated-URL model works commercially ([9to5Mac](https://9to5mac.com/2026/03/31/opera-neon-doubles-down-on-agentic-browsing-with-mcp-support/)). The UI, CLI and MCP must all call **one self-describing, schema-validated action catalogue** so the three surfaces cannot drift apart ([Ardia control-socket](https://github.com/ardia-browser/ardia/blob/main/docs/control-socket.md)).

**Safety should be deterministic first and model-judged second.** Five layers make this concrete:

1. **Isolated agent profile by default.** External MCP agents and background tasks run in a lazily loaded agent profile with its own cookies, as Brave does ([Brave](https://support.brave.app/hc/en-us/articles/41240379376909)). Driving the user's real logged-in profile becomes an explicit, time-boxed grant scoped to an origin set.
2. **Origin sets enforced in the browser process.** Each task carries read-only and act-on origins, in the style of Chrome's Agent Origin Sets ([Google](https://blog.google/security/architecting-security-for-agentic/)). They are enforced in the request handler and navigation policy, where the model cannot bypass them. Content from frames outside the set is withheld from the model, and model-generated URLs are checked deterministically against known origins to block exfiltration.
3. **A metadata-only alignment critic.** It sees the user's goal and the proposed action's metadata, never page text. Repeated vetoes hand control back to the user. It can run on a cheaper BYOK model or a small local model.
4. **CaMeL-lite taint tracking.** Every value extracted from a page carries provenance. A tainted value cannot become a navigation URL, a message recipient, a cross-origin form value or an MCP tool argument without approval. Full CaMeL cost 7 points of task success on AgentDojo (77% vs 84%) in exchange for provable security ([arXiv 2503.18813](https://arxiv.org/abs/2503.18813)). No open-source browser ships it, so dsurf would be first, and should scope it to these sinks.
5. **Hard rules.** Purchases, account creation and deletions are blocked by default, as in Claude in Chrome. The omnibox never falls back from a malformed URL to a prompt, which closes the Atlas omnibox attack. URL parameters never trigger prompts, which closes CometJacking and CoSnitch. Agent-memory writes need user confirmation, which closes Tainted Memories. Screenshots are treated as untrusted. Credentials go through a **password-blind vault fill** (Ardia #3429), and private tabs are refused ([Ardia #3429](https://github.com/ardia-browser/ardia/issues/3429)).

Plan v2's "approved 5 times, auto-allow?" rule should never apply to high-tier actions. That kind of habituation is exactly what injections exploit.

On models, BYOK should default to a frontier model for planning. Local models are useful for extraction, the critic and replays. BrowserOS itself says local LLMs are "not yet powerful enough for Agent Mode" ([BrowserOS docs](https://docs.browseros.com/features/local-models)), and the best open 27B agent trails frontier agents by more than 20 points on Online-Mind2Web ([Steel](https://leaderboard.steel.dev/results/)). Plan v2's "5–10x cost cut" from routing is a hypothesis to measure, not a target.

## Decisions, plan changes and a gated roadmap

### Engine and UI decisions

**Engine: CEF via cef-rs, Chrome style, exact-pinned (`=158.0.0`), behind an ArdiaCore-shaped `Engine` trait plus a mock backend.** The trait covers profiles (lazy load and unload), windows, tabs (open, restore, adopt, discard, freeze), native view handles, a DevTools channel, and an event sink with JSON payloads. The CEF backend implements it now, and a fork backend can implement it later without touching the UI or agent crates. Ardia proved this kind of migration ([spike](https://github.com/ardia-browser/ardia/blob/main/docs/ardiacore-spike.md)).

**The fork is a named contingency, not "optional".** It is triggered by any one of the following:

1. The Windows sandbox cannot be enabled through cef-rs's bootstrap path.
2. Discard emulation cannot preserve session history, and Chrome-style Memory Saver is unavailable.
3. Extensions, autofill or passkey parity is blocked the way it was for Ardia.
4. Origin-set enforcement needs hooks CEF does not offer.

When triggered, base the fork on **ungoogled-chromium (BSD-3), never Helium (GPL-3) or BrowserOS (AGPL-3)**. Do it only with three things in place: a funded 32-vCPU incremental CI with sticky disks, Windows cross-builds from Linux, and a second engine maintainer. Ardia's evidence makes the CI box the real gate ([engine-ci](https://github.com/ardia-browser/ardia/blob/main/docs/engine-ci.md)).

**UI: keep the web UI (Svelte 5) in a single sandboxed UI renderer, with no JS runtime in the browser process and all state in Rust.** Zen's customization culture is CSS "mods", which a web UI serves natively. Ardia's Windows build chose WebUI and its blocker list was "None fundamental", while the Rust GPUI path is 112k lines of Rust and has not shipped on Windows ([windows.md](https://github.com/ardia-browser/ardia/blob/main/docs/windows.md); [releasing](https://github.com/ardia-browser/ardia/blob/main/docs/releasing.md)). Native Windows behaviors such as Snap Layouts are reachable through `WM_NCHITTEST` mapping, as Ardia did. Revisit a GPUI-style Rust UI only after beta, and only if the UI renderer's measured cost exceeds its 60 MB budget.

### What changes from PLAN.md v2

| Area | Plan v2 | Change | Why |
|---|---|---|---|
| Engine | CEF; "own fork only if needed (Phase 6)" | CEF behind an ArdiaCore-shaped trait + mock; four explicit fork triggers; ungoogled base; CI-budget precondition | Ardia's CEF exit; Arc and Thorium maintenance lessons |
| Windows sandbox | Not mentioned | **Phase 1 hard gate**: renderer sandbox on via bootstrap.exe, verified in-app | Tauri docs: sandbox off on M138+ |
| Tab discard | Assumes "destroy renderer, restore on click" | Phase 1 test: history fidelity of close/recreate; probe Chrome-style Memory Saver | No evidence CEF exposes discarding |
| RAM targets | ≤220 MB / ≤500 MB / ≤900 MB absolute | Revised table above; relative-to-Chrome rows; equal-activity rows | Ardia: Chrome wins per tab; tuned fork at 290 MB |
| Freeze savings | Counted as savings | Counted for CPU only until measured | 83% is Edge's implementation |
| Profiles | Workspace cookie containers | Lazy load and idle unload for workspaces and the agent profile | Ardia: 1492 → 393 MiB |
| Agent perception | CDP AX tree from the agent runtime | Engine-side snapshot/refs/settle/hitTest/trusted click/compositor screenshot; no debugging port; per-tab CDP scope | Ardia, Playwright MCP, Nanobrowser |
| Workflows | Record, replay, LLM repair | Stagehand-style resolved-action cache with self-heal as the core mechanism | Proven pattern |
| MCP server | "Your real logged-in browser" | Isolated agent profile by default; stdio bridge + named pipe + Authenticode doorbell; real profile only by scoped, time-boxed grant | Brave isolation; unauthenticated-port risk |
| Control API | Control socket + CLI | One schema-validated action catalogue shared by UI/CLI/MCP; consent re-checked after awaits | Ardia control-socket |
| Safety | Risk tiers, untrusted wrapping, learned auto-allow | Add origin sets in the browser process, metadata critic, taint tracking, hard blocks, omnibox and URL-param rules, vault fill; never auto-allow high tier | Chrome, CaMeL, documented attacks |
| Product emphasis | Act-heavy | Ask/cross-tab synthesis as the daily feature | Dia 9.6 cross-tab with no agent |
| DRM | Not mentioned | Ship without Widevine on Windows; document it; pursue a license later | Ardia has none |
| Schedule | 16 weeks to public beta | Gate-based phases; expect ~6–9 months | Ardia: ~5 months to Windows with 2 core devs + agents |
| Updates | CEF "about every 4 weeks" | SLA: ship a Chrome stable security bump within 7 days | Genspark lag criticism |
| Licensing | MPL-2.0, no GPL copied | Keep that, and also: no Helium/Riptide/Cromite (GPL) or BrowserOS/Skyvern (AGPL) code; Ardia files only if a file-level Apache-2.0 header is verified, otherwise clean-room; download filter lists at runtime and check their terms | Licenses in the tables above |

On licensing, Ardia's README states its own source files are Apache-2.0 while the distributed binary is GPL-3 because of Helium's patches ([README](https://github.com/ardia-browser/ardia/blob/main/README.md)). Apache-2.0 is compatible with MPL-2.0, but the safe default is still clean-room reimplementation of ideas. The tables above show those ideas are documented well enough to rebuild without the code. Filter-list licensing was not researched in these notes and needs a check before any lists are bundled.

### Roadmap with exit criteria

| Phase | Scope | Exit criteria (all required) |
|---|---|---|
| **0 Groundwork** (1–2 wk) | Workspace, Windows + Linux CI, MPL-2.0, branding IDs, `Engine` trait + `MockEngine`, pinned `cef` | CI green on both OSes; UI tests run against the mock |
| **1 Engine gates** (2–4 wk) | cef-rs Chrome-style window on Windows; sandbox via bootstrap; in-process DevTools channel; discard emulation; UI overlay over content; baseline benchmark harness | **Sandbox verified on**; AX snapshot through the in-process channel with no port; discard/restore keeps history (or fork trigger logged); blank-tab baseline vs Chrome recorded with private-WS summation |
| **2 Lean core** (4–6 wk) | Tabs, session restore, discard + freeze + RAM governor, adblock-rust, lazy profiles, feature cuts, `dsurf-bench` with WPR in CI | Revised hard targets met on rows 1–3; CI fails on a >5% regression; Chrome security bump done within 7 days at least once |
| **3 Zen UI** (6–8 wk, overlaps 4) | Vertical tabs, essentials, workspaces, split, compact, glance, palette, CSS mods, Ask mode | UI renderer ≤60 MB; shell crash recovery; author daily-drives it for 2 weeks |
| **4 Agent core + safety** (6–8 wk) | Engine-side primitives, Act mode, isolated agent profile, origin sets, critic, taint sinks, hard blocks, vault fill, audit timeline | ≥60% on a 30-task **live, write-heavy** eval; **100% of high-tier exfiltration injections blocked** in a ≥50-case suite covering URL params, omnibox, screenshots, calendar/email and memory writes |
| **5 Agent product + MCP** (6–8 wk) | MCP stdio bridge + pipe + doorbell, background/parallel in the agent profile, inbox, action cache + self-heal, scheduler, MCP client | MCP refuses unauthenticated and unapproved clients (tested); cached replays run with zero LLM calls on unchanged pages; ≥75% eval; **Windows public beta** |
| **6 Linux** (4–6 wk) | Wayland/X11, packaging, Unix-socket control with uid + doorbell | Same RAM and eval gates on Linux; no open crash bugs in the agent multi-tab path (Ardia #4544-class) |
| **7 Fork decision** (review) | Evaluate the four triggers against Phase 1–6 data | Either "stay on CEF" recorded, or a fork kickoff with CI funded, a second maintainer, an ungoogled base and a no-fuzz series tool |

## Conclusion

The space dsurf wants is open because the market moved away from it. Labs retreated to extensions and cloud VMs, Arc died of maintenance, and the only open agentic fork is AGPL. An MPL-2.0, BYOK, MCP-native browser with an isolated agent profile on Windows and Linux has no direct competitor. What will decide dsurf's fate is mostly not RAM or UI polish. It is whether it can stay on current Chromium with a hardened sandbox while running an agent that hostile pages cannot turn against the user. That argues for CEF now, because it lets the security and agent work start immediately on a machine that cannot build Chromium. It also argues for designing every layer above the engine as if the fork is coming, because Ardia's history suggests a serious Chromium browser eventually needs Chrome's own pieces back.

Two open questions should be answered with code in the first month rather than research. Does cef-rs's bootstrap path really give a sandboxed Windows build? Can close-and-recreate discarding keep history well enough for users not to notice? If either answer is no, the fork decision moves from Phase 7 to Phase 1, and funding a CI box becomes the project's first real expense. dsurf's credibility will also rest on two numbers it publishes honestly: blocked-injection rates and equal-activity RAM against Chrome. No competitor publishes either.
