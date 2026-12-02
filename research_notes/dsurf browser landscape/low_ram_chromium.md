# Reducing RAM in Chromium-based browsers (for dsurf: CEF via Rust, possible later fork) — research notes, Nov 2026

Scope note: about 19 tool calls. Primary sources were Chromium docs, Chrome/Edge/Brave blogs and Notebookcheck. Several requested items, such as exact CEF switch behaviour and exact `--disable-features` names, could not be checked in this session and are listed under Gaps. Items marked "[background knowledge, unverified]" come from prior knowledge, not from a source fetched here, and should be checked before anyone relies on them.

## 1. How Chromium memory is distributed; process model, site isolation, limits, allocators

### Takeaway
Renderer processes dominate memory, and V8 is often 40–60% of a renderer. Site isolation (site-per-process) adds roughly 10–13% on desktop (2018 figure). Chromium already has a "soft" process limit with same-site process reuse, a spare renderer, and extension caps. Those are the safe levers. Turning site isolation off is the lever that weakens security.

### Cited Findings
- Desktop default is Full Site Isolation (site-per-process): each renderer is locked to one site (scheme + eTLD+1). Process-per-site is a historical model that Chromium still uses for limited cases such as the NTP, extensions and error pages. — [Chromium: Process Model and Site Isolation](https://chromium.googlesource.com/chromium/src/+/main/docs/process_model_and_site_isolation.md)
- Desktop has a soft process limit based on client memory. Over the limit, Chromium reuses same-site processes at random. In the doc's example with a limit of 100, a new example.com tab shares a process but a chromium.org tab becomes the 101st process. Reuse only happens within the same profile, StoragePartition, crossOriginIsolated status and ProcessLock. Android sets no soft limit and relies on the OS to kill processes. — [Process Model doc](https://chromium.googlesource.com/chromium/src/+/main/docs/process_model_and_site_isolation.md)
- OOPIFs and fenced frames reuse an existing same-site process even below the limit, to keep the process count low. — [Process Model doc](https://chromium.googlesource.com/chromium/src/+/main/docs/process_model_and_site_isolation.md)
- Spare renderer: Chromium often pre-creates a spare RenderProcessHost (a live but unlocked renderer) to avoid startup latency. On Android, an unused renderer is created while the NTP is visible. — [Process Model doc](https://chromium.googlesource.com/chromium/src/+/main/docs/process_model_and_site_isolation.md)
- Extensions never share processes with each other or with web pages. They may use at most one third of the process limit. — [Process Model doc](https://chromium.googlesource.com/chromium/src/+/main/docs/process_model_and_site_isolation.md)
- Android: Partial Site Isolation applies only on devices with 2 GB of RAM or more. It isolates sites the user logs into, sites where a password or OAuth was used, and sites that send COOP. Below about 2 GB, Site Isolation and OOPIFs are disabled. "Citadel" checks are weaker than the "Jail" locks. — [Process Model doc](https://chromium.googlesource.com/chromium/src/+/main/docs/process_model_and_site_isolation.md)
- Single-process mode cannot use the sandbox and cannot survive renderer crashes. It exists for old low-resource WebView and for debugging. — [Process Model doc](https://chromium.googlesource.com/chromium/src/+/main/docs/process_model_and_site_isolation.md)
- Site isolation overhead: about 10–13% on desktop in Chrome 67 with all sites isolated and many tabs open, and about 3–5% on Android when isolating sites users log into. These are 2018 figures and old. — [Chromium Site Isolation page](https://chromium.org/Home/chromium-security/site-isolation)
- V8 accounts for up to 60% of renderer memory on desktop, 40% on average. Pointer compression put the heap in a 4 GB "cage" with 32-bit offsets. — [V8 blog: Pointer Compression](https://v8.dev/blog/pointer-compression) (2020)
- V8 8.0 pointer compression cut heap size by up to about 40% with no performance hit, according to InfoQ (2019, old). The design doc projected about 35%. — [InfoQ](https://www.infoq.com/news/2019/12/v8-8-0-heap-reduction); [V8 docs](https://chromium.googlesource.com/v8/v8.git/+/main/docs/heap/pointer-compression.md)
- Pointer compression was also extended to Oilpan, Blink's C++ GC heap. — [V8 blog: Oilpan pointer compression](https://v8.dev/blog/oilpan-pointer-compression)
- PartitionAlloc-Everywhere (2021) is a slab-based central allocator with a minimal per-thread cache, used across processes. Its numeric savings could not be extracted because the page body did not load. — [Chromium blog 2021](https://blog.chromium.org/2021/04/efficient-and-safe-allocations-everywhere.html)
- Renderer memory caps: Chromium developers said the sandbox enforces per-renderer virtual memory limits. A 2020 post, updated in 2023, says the limit can reach 16 GB and later 1 TB. Sources conflict and are dated. — [textslashplain: Browser memory limits](https://textslashplain.com/2020/09/15/browser-memory-limits/)

### Inferences
- For dsurf the biggest wins that keep security intact come from three places: (a) fewer live renderers, through tab discarding or freezing and through relying on soft-limit same-site reuse; (b) fewer background services and components (section 5); and (c) content blocking (section 4). Reducing isolation, for example with process-per-site for everything or `--renderer-process-limit`, trades security for memory and should be avoided or confined to low-RAM devices, where Android's partial-isolation heuristics are a precedent.
- [background knowledge, unverified] Relevant switches exist in Chromium: `--renderer-process-limit=N`, `--process-per-site`, `--disable-site-isolation-trials`, and `--js-flags=--max-old-space-size=N` for the V8 heap cap. The spare renderer can reportedly be disabled with a feature flag such as `SpareRendererForSitePerProcess`. Back/forward cache memory is controlled by the `BackForwardCache` feature and its cache-size parameters. Verify every name against the target Chromium version's `content_features.cc` and `chrome_switches.cc`.
- Pointer compression and PartitionAlloc are already on in official desktop builds, so they are not a differentiator unless a fork disables them.

### Gaps
- No 2024–2026 measurement of site-isolation overhead was found; the 10–13% figure is from 2018.
- No current per-process breakdown (browser, GPU, network, renderers) from a recent memory-infra study was found.
- No measured savings from disabling the spare renderer or limiting back/forward cache entries were found.
- PartitionAlloc numbers are missing because the page fetch failed.

## 2. Tab lifecycle: Memory Saver, sleeping tabs, freezing, Page Lifecycle API

### Takeaway
Chrome discards inactive tabs, which frees almost all of their memory but requires a reload. Edge "sleeps" (freezes) tabs first, saving about 83% of each tab's memory without a reload, and discards later. Chrome 133+ also freezes CPU-heavy background tabs when Energy Saver is on. The Page Lifecycle API (freeze/resume events, `document.wasDiscarded`) lets pages cooperate with both.

### Cited Findings
- Chrome Memory Saver has three modes: Moderate ("responds to system needs"), Balanced ("weighs browsing habits and system needs", the default) and Maximum ("deactivates tabs sooner"). Google publishes no exact timeouts and no GB or percentage savings figures in the October 2024 announcement. Some press coverage uses the names Standard and Advanced. — [Google blog Oct 2024](https://blog.google/products/chrome/google-chrome-performance-controls-october-2024/); [Chrome Help](https://support.google.com/chrome/answer/12929150?hl=en)
- Inactive (discarded) tabs reload when the user reopens them. — [Chrome Help](https://support.google.com/chrome/answer/12929150?hl=en)
- Edge 105+ automatically sleeps high-resource tabs when device memory is near its limit. Sleeping a tab saves 83% of its memory on average. 1.38 billion tabs were slept in September 2022. Sleeping tabs resume without a reload, whereas discarded tabs need a full reload. — [Edge blog Dec 2022](https://blogs.windows.com/msedgedev/2022/12/06/sleeping-tabs-edge-105-sleep-before-discarding/)
- Earlier Edge figures: 2022 said 85% memory and 99% CPU saved per sleeping tab. The 2020 launch said 32% average whole-browser memory reduction, and early testing showed a 26% median. — [Edge blog Apr 2022](https://blogs.windows.com/msedgedev/2022/04/07/sleeping-tabs-edge-100-improvements/); [Edge blog Dec 2020](https://blogs.windows.com/msedgedev/2020/12/09/sleeping-tabs-beta-performance/)
- Windows Central reported 6 billion tabs slept and 273.7 PB of RAM saved over 28 days, which is about 39 MB per tab by the search summary's arithmetic. — [Windows Central](https://www.windowscentral.com/software-apps/microsoft-edge-put-6-billion-tabs-to-sleep-over-the-last-month)
- Chrome 133 (Feb 2025) freezes CPU-intensive background tabs, or more precisely browsing context groups, only while Energy Saver is active. Tabs doing video conferencing or playing audio are exempt, and eligibility is visible at chrome://discards. Chrome said it intends to expand freezing to more situations, with APIs such as Progress Notification to opt out. — [Chrome for Developers, Jan 20 2025](https://developer.chrome.com/blog/freezing-on-energy-saver)
- Page Lifecycle states are discrete and system-initiated (frozen, discarded). Chrome 68 added the `freeze` and `resume` events, and `document.wasDiscarded` lets a page restore its view state after a discard. A discarded tab consumes no renderer memory. — [Chrome Page Lifecycle API](https://developer.chrome.com/docs/web-platform/page-lifecycle-api); [WICG spec repo](https://github.com/WICG/web-lifecycle)
- Embedder precedent: Qt WebEngine exposes lifecycle states (active, frozen, discarded) to embedders and ships an example that auto-freezes and auto-discards background tabs. — [Qt WebEngine lifecycle example](https://doc.qt.io/qt/qtwebengine-webenginequick-lifecycle-example.html)

### Inferences
- Edge's 83% per-tab saving for sleeping (freezing) is the best published number for "freeze before discard". Discarding frees more, essentially the whole renderer, but loses JS state.
- [background knowledge, unverified] On discard, Chromium keeps the tab's navigation entries (session history, URL, scroll position and form state in PageState) in the browser process. On restore it reloads from the network or HTTP cache, so in-memory JS state, unsaved non-form state and WebSocket connections are lost. Verify this against `chrome/browser/resource_coordinator/` and the `TabLifecycleUnit` code.
- A dsurf design could freeze background tabs quickly (Edge-style), then discard after longer idle periods or under memory pressure. It should exempt tabs playing audio, using WebRTC or holding unsaved forms, as Chrome and Edge do.

### Gaps
- No primary source was found on Opera, Vivaldi or Brave tab-hibernation implementations or their savings.
- Chrome's exact Memory Saver timeouts per mode are not published.
- No measured savings figure from Google for Memory Saver was found in 2024–2026 sources.

## 3. Measured RAM comparisons across browsers (2024–2026)

### Takeaway
Independent tests are low-rigor and inconsistent, but mainstream Chromium browsers cluster within about 10% of each other. Brave is consistently lower, mostly because of ad blocking. Firefox is often somewhat lower with few tabs. Large claims for Thorium and Helium rest on informal tests.

### Cited Findings
- Notebookcheck (March 2025; Windows 10 22H2, i7-1195G7, 16 GB RAM; 4 tabs: two notebookcheck pages, a YouTube channel page and the About page; Task Manager sum of browser processes): Cốc Cốc 1968 MB, Opera Air 1697, Opera GX 1586, Vivaldi 1536 (batch 2), Opera 1523, Chrome 134 1516, Edge 134 1486, Firefox 136 1327, Sleipnir 1228, Maxthon 1222, Yandex 1194, Whale 1176, QQ 1863 (batch 2), **Brave 134 860 MB** (batch 2). Batch 1 was the average of two runs; batch 2 was a separate day. — [Notebookcheck](https://www.notebookcheck.net/Checking-how-much-RAM-popular-Web-browsers-use.975889.0.html)
- Brave's own 2026 benchmark measured Brave about 1.2 GB, Chrome about 1.75 GB, Edge 1.62 GB and Firefox 1.65 GB. This is a vendor claim; Techwalla notes Brave is grading its own homework. — [Techwalla](https://www.techwalla.com/13780209/brave-vs-chrome-vs-edge-vs-firefox-performance-explained)
- SlashGear: at 4 tabs Opera was the heaviest Chromium browser (1260–1280 MB). At 20 tabs Edge was highest at 3200–3250 MB versus Chrome at 2850–2900 MB. Methodology details are limited. — [SlashGear](https://www.slashgear.com/1753454/what-web-browser-uses-least-ram-explained)
- Zen versus Firefox (personal blog): Zen was slightly heavier at baseline, but the test counted only the main process. The author notes that content and utility processes nearly double the total. — [jitbit blog](https://www.jitbit.com/alexblog/zen-review-benchmark/)
- Thorium: one reviewer reported a single tab at 642 MB in Chrome versus 81 MB in Thorium, and a YouTube test at 433 versus 197 MB. These numbers are almost certainly per-process rather than summed across processes; treat them as dubious. Chrome scored better on benchmarks in the same review. — [WindowsReport](https://windowsreport.com/thorium-browser-vs-chrome/); [pbxscience "up to 87% less"](https://pbxscience.com/thorium-browser-uses-up-to-87-less-ram-than-chrome/)
- Helium (built on ungoogled-chromium, still beta-quality per its GitHub): only qualitative "uses less RAM than Chrome/Brave" impressions were found. — [GitHub imputnet/helium](https://github.com/imputnet/helium); [deepakness blog](https://deepakness.com/blog/helium-browser/)
- ProPakistani published a Sept 2026 RAM/CPU comparison. It was not fetched, so its methodology is unknown. — [ProPakistani](https://propakistani.pk/2026/09/08/here-is-how-much-ram-and-cpu-internet-browsers-use/)

### Inferences
- What explains the differences: (1) ad and tracker blocking, since fewer third-party iframes means fewer OOPIF renderers and less JS heap, which is Brave's lead; (2) bundled extra processes and features such as sidebars, AI panels, VPN, built-in messengers and extension-like components (Opera Air, Cốc Cốc, Opera GX run higher); (3) background services and component downloads; (4) measurement noise from Task Manager summation and shared-memory double counting.
- No credible source shows a Chromium fork using about 87% less RAM for the same content. Realistic targets are a 20–45% reduction on ad-heavy pages from blocking, plus large per-tab savings from freezing and discarding.

### Gaps
- No rigorous 2024–2026 benchmark covers Arc, Zen, Helium, Thorium, Vivaldi and Chrome under identical conditions with PSS or private-memory metrics.
- The ProPakistani 2026 article was not examined.

## 4. Content blocking and memory; adblock-rust footprint

### Takeaway
Blocking ads and trackers lowers page memory, and Brave's Notebookcheck figure is about 43% below Chrome's on a YouTube-heavy load. The blocker itself costs memory: Brave's 2025 FlatBuffers rewrite cut adblock-rust's footprint by 75%, about 45 MB with default lists.

### Cited Findings
- Brave rewrote adblock-rust to store filters in FlatBuffers (zero-copy) instead of heap-allocated Vecs and HashMaps. The result is a 75% reduction in adblock engine memory, about 45 MB saved with default lists (around 100k filters), and more with extra lists. It shipped in Brave 1.85, with more in 1.86, on desktop, Android and iOS. Other changes: stack-allocated vectors cut allocations by 19% and build time by about 15%; tokenizing common regex patterns made matching 13% faster; sharing resources across engine instances saves about 2 MB on desktop; internal resource storage shrank by 30%. — [Brave privacy update #36](https://brave.com/privacy-updates/36-adblock-memory-reduction)
- Brave measured the whole browser process (1.79.118 vs 1.85.118) at 162 MB down to 104 MB, according to the search summary. The Register reported intermediate steps, 119 MB to 108 MB by October 2025. A Brave engineer noted that run-to-run fluctuation is common. — [The Register, Jan 2026](https://www.theregister.com/2026/01/06/brave_refurbishes_rust_adblocking_engine/); [Shivan Kaul Sahib substack](https://shivankaul.substack.com/p/adblock-memory-reduction)
- Brave's older claim is 33–66% less memory than Chrome. This is a vendor claim, older, and its conditions were not checked here. — [Brave: Memory Savings](https://brave.com/memory-savings-in-brave/)
- Notebookcheck found that ad blocking helps lower usage, with Brave 860 MB versus Chrome 1516 MB on the same 4-tab load. — [Notebookcheck](https://www.notebookcheck.net/Checking-how-much-RAM-popular-Web-browsers-use.975889.0.html)

### Inferences
- dsurf is Rust-based, so embedding adblock-rust (MPL-2.0) in the browser process is natural. It should use a recent FlatBuffers-based version and share one engine instance across profiles and tabs to avoid duplicating about 100 MB-class structures.
- Native network-level blocking costs less than a uBlock Origin MV3 extension, because an extension needs its own renderer process. This is an inference; no uBO memory study was found.

### Gaps
- No independent 2024–2026 study isolating uBlock Origin's or uBO Lite's memory effect was found.

## 5. Chromium features and components to disable (memory and disk)

### Takeaway
The best-documented item is the on-device AI model (Gemini Nano, `weights.bin`, about 4 GB on disk in the OptGuideOnDeviceModel folder), controlled by the `optimization-guide-on-device-model` and `prompt-api-for-gemini-nano` flags or an enterprise policy. Exact `--disable-features` names for that and for other components were not verified in this session.

### Cited Findings
- Chrome silently downloads a Gemini Nano model of about 4 GB (`weights.bin`) into `User Data\OptGuideOnDeviceModel`. Deleting it alone does not help because Chrome re-downloads it. Users must disable the `#optimization-guide-on-device-model` and `#prompt-api-for-gemini-nano` flags, or the Settings > System "On-device AI" toggle where present, or apply enterprise policy. Reported in May 2026. — [Malwarebytes, May 2026](https://www.malwarebytes.com/blog/news/2026/05/google-chromes-silent-4gb-ai-download-problem); [PCWorld](https://www.pcworld.com/article/3132803/chrome-silently-downloads-a-4gb-ai-model-heres-how-to-remove-it.html); [Android Authority](https://androidauthority.com/how-to-disable-chrome-gemini-nano-delete-weights-bin-3665109); [MacRumors](https://www.macrumors.com/how-to/stop-chrome-downloading-hidden-4gb-file/)
- Helium is built on ungoogled-chromium, which strips Google service integrations. This is a precedent for a component-stripped build. — [GitHub imputnet/helium](https://github.com/imputnet/helium)

### Inferences
- [background knowledge, unverified; check each against the target Chromium/CEF version] Candidate switches and features:
  - `--disable-features=OptimizationGuideModelDownloading,OptimizationHints,OptimizationGuideOnDeviceModel` (AI model and hints).
  - `--disable-component-update` (blocks component downloads, including translate models, but also CRLSet and certificate revocation updates, which is a security cost).
  - `--disable-features=Translate,TranslateUI`.
  - `--disable-features=MediaRouter,DialMediaRouteProvider` (Cast).
  - `--disable-background-networking`.
  - `--no-pings`.
  - `--disable-features=Prerender2` and `NoStatePrefetch`; preconnect and prefetch via `NetworkPrediction` prefs (prerender holds a full extra renderer).
  - `--disable-features=SpareRendererForSitePerProcess`.
  - `--disable-breakpad` / crash reporting.
  - `--disable-features=BackForwardCache` (saves memory but slows back navigation).
- Security note: do not disable component updates wholesale, because CRLSets, Safe Browsing lists and certificate data arrive as components. Disable specific features instead.
- Prefer compile-time GN args in a future fork (for example, dropping optimization_guide or media router) over runtime flags.

### Gaps
- No primary Chromium source listing the exact feature names for the optimization guide, Translate, MediaRouter or prerender was fetched.
- No measured RAM savings per disabled component were found.

## 6. CEF specifics

### Takeaway
Little measured data exists on CEF's memory relative to Chrome. CEF has used the same multi-process architecture since M125; the Alloy bootstrap was deprecated around M127, and Chrome style is recommended for windowed apps. No evidence was found that CEF exposes Chrome's tab discarding or Memory Saver to embedders; dsurf would likely need to implement lifecycle (freeze/discard) itself.

### Cited Findings
- Starting in M125, the CEF Alloy runtime was split into separate "style" and "bootstrap" components. Windowed apps using Alloy style "may wish to use Chrome style" for more default functionality. The Alloy bootstrap was deprecated and slated for removal around M127. — [cef-announce](https://groups.google.com/g/cef-announce/c/s1WaovAopFo)
- The CEF GeneralUsage wiki documents the process model and command-line handling via `OnBeforeCommandLineProcessing`. It was not fetched in detail. — [CEF wiki GeneralUsage](https://bitbucket.org/chromiumembedded/cef/wiki/GeneralUsage)
- Known pitfall in long-running CEF apps: memory grows when browser instances are not reused or closed (IronPDF guidance on browser pooling). — [IronPDF troubleshooting](https://ironpdf.com/troubleshooting/cef-chromium-memory-usage/)
- Users of CEF-embedding apps (MATLAB, Adobe) report excessive "CEF Helper" RAM and GPU use. These are anecdotes. — [MathWorks answers](https://nl.mathworks.com/matlabcentral/answers/767081-cef-helper-ate-all-my-ram-and-abused-my-gpu-what-is-it-doing)
- Uniface exposes a CEF renderer cache setting, a sign that embedders tune renderer reuse. — [Uniface docs](https://documentation.uniface.com/10/uniface/configuration/reference/iniSettings/CefRendererCache.htm)

### Inferences
- [background knowledge, unverified] CEF Chrome style includes `chrome/` layer code, so features such as Memory Saver, optimization guide and component updater may be compiled in but only partly wired. Whether `TabManager` or discarding works in CEF Chrome style should be tested via chrome://discards in cefclient. CEF exposes `CefBrowserHost::WasHidden()` and `SetAudioMuted`. A freeze or discard implementation could use hidden state (which throttles timers) plus closing and recreating the browser with saved URL and history (discard emulation), or DevTools `Page.setWebLifecycleState` ("frozen"/"active") through `CefBrowserHost::SendDevToolsMessage`. The DevTools route is a plausible way to get real freeze semantics in CEF.
- [background knowledge, unverified] Commonly used CEF memory switches: `--renderer-process-limit`, `--disable-gpu`/`--disable-gpu-compositing` (headless/OSR only; can raise CPU), `--js-flags=--max-old-space-size=`, and `--disable-extensions`. Each needs a security and compat check.

### Gaps
- No measured CEF-versus-Chrome memory comparison was found.
- No CEF forum or GitHub thread on discard/freeze support was located (the CEF issue tracker moved to GitHub, chromiumembedded/cef).
- Whether Chrome-style CEF honors Memory Saver prefs is unknown.

## 7. Memory measurement methodology

### Takeaway
Use PSS (or private plus a proportional share of shared memory) on Linux and private working set or private bytes (commit) on Windows, summed over all browser processes. Do not sum Task Manager "Working set" or RSS, because shared pages get double counted. Chromium's own vocabulary warns that commit semantics differ by OS.

### Cited Findings
- Chromium's memory key concepts: PSS charges each process 1/N of shared resident pages, so PSS sums correctly across processes but varies with context (adding tabs lowers earlier tabs' PSS). File-backed shared regions are usually excluded from Chrome reports. Anonymous shared memory is attributed to exactly one process. — [Chromium docs: memory key concepts](https://chromium.googlesource.com/chromium/src/+/main/docs/memory/key_concepts.md)
- Windows commits on allocation while Unix commits on first touch. Windows discard APIs reduce physical RAM without releasing commit. Platform tools of record are VMMap (Windows), vmmap (macOS) and /proc/<pid>/smaps (Linux). — [Chromium key concepts](https://chromium.googlesource.com/chromium/src/+/main/docs/memory/key_concepts.md)
- Comparison pitfall in practice: the Zen review counted only the main process, missing content and utility processes that nearly double usage. — [jitbit](https://www.jitbit.com/alexblog/zen-review-benchmark/)
- Notebookcheck's method was the Task Manager total of all browser processes after loading 4 tabs. It did not control for ads (live sites) or idle time. — [Notebookcheck](https://www.notebookcheck.net/Checking-how-much-RAM-popular-Web-browsers-use.975889.0.html)

### Inferences
- [background knowledge, unverified] Chrome's Task Manager "Memory footprint" column is private memory footprint: on Windows roughly private commit, on Linux roughly private and swapped anonymous memory, on macOS phys_footprint. The memory-infra tracing (chrome://tracing, "memory-infra" category) breaks this down by allocator (V8, PartitionAlloc, Skia, cc, gpu). See `docs/memory-infra/`.
- Recommended dsurf benchmark protocol:
  - Fixed, recorded page sets, offline-replayed via WPR or a proxy so ads are identical across browsers.
  - The same extension set.
  - Measure at T+60 s and T+5 min after load.
  - Sum PSS across processes on Linux (smem or smaps_rollup) and private working set or commit on Windows.
  - Report per-process-type breakdown and repeat at least 3 runs.
  - Report with Memory Saver/sleeping on and off.
  - Include GPU process and utility processes.

### Gaps
- `docs/memory-infra/README.md` and the Task Manager metric definitions were not fetched.
