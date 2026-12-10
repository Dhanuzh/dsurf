# Rust Browsers, Browser Shells and Rust Tooling for Embedding/Driving Chromium (as of 30 Nov 2026)

Research date: 2026-11-30. Items marked **[unverified]** come from training knowledge (cutoff mid-2026) or a single secondary source, and could not be confirmed with a fetched primary source in this pass.

## Servo and servoshell: release, compat, embedding API, memory, governance, daily-driver viability

### Takeaway
Servo is very active in 2026. It ships roughly monthly numbered releases (0.1.0 in March 2026 through 0.8.0 in November 2026), has been on crates.io since April 2026 with an embedding API that is still changing, and is governed by Linux Foundation Europe with modest donation funding (about $8k/month). Real-world compatibility is improving fast (CSS Grid on by default from about October 2026), but it is still not a credible daily-driver engine for a 2026 product. It is better seen as a long-horizon "watch" option than a base for dsurf.

### Cited Findings
- Latest release is Servo 0.8.0 (9 Nov 2026), per the Wikipedia infobox. — [Wikipedia: Servo](https://en.wikipedia.org/wiki/Servo_(software))
- The "October in Servo" post (2026-11-25) says 0.8.0 "contains all of the changes we landed in October": 588 commits, a record. — [servo.org: October in Servo](https://servo.org/blog/2026/11/25/october-in-servo/)
- 2026 release cadence: 0.1.0 in March, when servoshell was renamed from `servo` to `servoshell` ([March in Servo](https://servo.org/blog/2026/04/30/march-in-servo/)). 0.2.0 in April with a new Android UI ([April in Servo](https://servo.org/blog/2026/05/31/april-in-servo/)). 0.3.0 in May with `--userscripts` and `--host-file` ([May in Servo](https://servo.org/blog/2026/06/30/may-in-servo/)). 0.4.0 in June, with drag-and-drop file opening on desktop and Android 13+ ([June in Servo](https://servo.org/blog/2026/07/31/june-in-servo/)). 0.5.0 in July with Linux aarch64 binaries ([July in Servo](https://servo.org/blog/2026/08/31/july-in-servo/)). Also [Tux Machines: Servo 0.4.0](https://news.tuxmachines.org/n/2026/08/01/Servo_0_4_0_released.shtml).
- The earliest tagged version, v0.0.1, came out on 20 Oct 2025. — [Wikipedia](https://en.wikipedia.org/wiki/Servo_(software))
- "Servo is now available on crates.io" (2026-04-13). The initial crates.io release was described as an LTS version. — [servo.org blog index](https://servo.org/blog/)
- Recent blog headlines: "August in Servo: CSS Grid, text selection" (2026-10-09), "September in Servo: <progress>, rounded rectangles" (2026-11-05), "October in Servo: video captions and inert content" (2026-11-25). — [servo.org blog](https://servo.org/blog/)
- Embedding API churn in 0.8.0:
  - `NetworkManager::set_online_state` added.
  - `devtools` cargo feature, on by default, can be disabled to shrink the binary. It is also part of a new `default_tooling` feature.
  - C API gained per-WebView HiDPI scale and resize, plus f64 prefs.
  - `layout_grid_enabled` pref removed because Grid is now default. Four prefs renamed.
  - Android Compose migration completed.
  — [October in Servo](https://servo.org/blog/2026/11/25/october-in-servo/)
- Compat work is driven by real sites: DuckDuckGo and Gumroad improvements (July), "real world compat" and SharedWorker (June), mp4 compat (May), and a Flutter-web hang fixed (October). No WPT pass-rate figures were found in the posts I fetched. — [servo.org blog](https://servo.org/blog/), [October in Servo](https://servo.org/blog/2026/11/25/october-in-servo/)
- Memory work in October 2026: shrunk types, allocation reductions, fewer GC interactions, and leak fixes in network requests, JS modules and timers. No absolute RAM figures were published. — [October in Servo](https://servo.org/blog/2026/11/25/october-in-servo/)
- Governance: Servo is a project of Linux Foundation Europe, which took over after Mozilla's 2020 layoffs. External funding revived the team in January 2023. — [Wikipedia](https://en.wikipedia.org/wiki/Servo_(software)), [October in Servo](https://servo.org/blog/2026/11/25/october-in-servo/)
- Funding: recurring donations are 8057 USD/month (down 2% from September), and 37 GitHub users sponsor via thanks.dev. "Your Donations at Work: One Year of Sponsored Servo Development" was published 2026-09-15. — [October in Servo](https://servo.org/blog/2026/11/25/october-in-servo/), [servo.org blog](https://servo.org/blog/)
- Igalia is named as a developer of the project. — [Wikipedia](https://en.wikipedia.org/wiki/Servo_(software)). **[unverified, training knowledge]** Igalia employs most of the core team and NLnet/NGI grants fund parts of the work, for example [NLnet Servo-Multibrowsing](https://nlnet.nl/project/Servo-Multibrowsing/) and [NLnet Servo DX](https://nlnet.nl/project/Servo-DX/).

### Inferences
- Version numbers are still below 1.0, embedding API prefs and features are renamed every release, and CSS Grid only became default in late 2026. Building a daily-driver browser on Servo in 2026 would mean users hitting broken sites regularly, with no Chrome extensions, no Widevine DRM path and no CDP.
- Servo's donation budget (about $100k/year) is orders of magnitude below Chromium's investment. Its viability depends on Igalia, grants and sponsors.
- For dsurf, Servo could be a future secondary or "lite" engine for agent reading tasks. It is not a replacement for Chromium/CEF.

### Gaps
- No published WPT pass percentage or measured servoshell RAM figures for 2026 were found.
- The exact cadence and sizes of the Igalia and NLnet funding shares were not confirmed for 2026.

## Verso and other Servo-based browsers

### Takeaway
Verso, the Servo-based browser from versotile-org (led by Wu Yu Wei / wusyong, a Tauri maintainer), is effectively dead. Its GitHub repo was archived on 2025-10-08, and the project itself pointed users to servoshell. No other Servo-based desktop browser with traction was found.

### Cited Findings
- A July 2026 post says Verso is "no longer maintained" and its GitHub mirror was archived 2025-10-08. The repo cited "limited manpower and funding" and said servoshell "will likely provide a better user experience". — [youngju.dev (2026-07-17)](https://www.youngju.dev/blog/2026-07-17-servo-embedding-crates-io-verso-archived.en)
- Development moved to GitLab (gitlab.com/verso-browser/verso) in March 2025, with GitHub as a mirror. AlternativeTo lists it as discontinued. — [GitHub versotile-org/verso](https://github.com/versotile-org/verso), [AlternativeTo](https://alternativeto.net/software/verso-browser/about)
- Verso had NLnet grants (Verso, Verso Views, Verso Profile). — [NLnet Verso](https://nlnet.nl/project/Verso/), [NLnet Verso Views](https://nlnet.nl/project/Verso-Views/)
- Background on the UI design: [wusyong blog: Behind the Scenes of Verso](https://wusyong.github.io/posts/verso-ui), [servo.org: building browser (2024)](https://servo.org/blog/2024/09/11/building-browser/)

### Inferences
- Verso's failure is a cautionary data point: a small team tried to build a product browser on an immature engine and ran out of resources. It supports the Chromium/CEF choice for dsurf.

### Gaps
- I could not confirm the archive notice directly on GitHub or GitLab. The archive date comes from a single secondary blog.

## Ladybird: status, alpha date, Rust/Swift, relevance

### Takeaway
Ladybird shipped its first public alpha on 23 Nov 2026 for macOS and Linux, with no Windows build. In February 2026 it announced a move toward Rust, starting with LibJS and using AI-assisted translation. Reports conflict on how far the Rust port has gone. It is an independent engine, not Chromium, so it is irrelevant as a dsurf base but notable as competition and context.

### Cited Findings
- Alpha released for macOS and Linux (Flatpak, Ubuntu and Fedora binaries). No Windows build. The team warns some sites will break and makes "no promises about security today". — [Phoronix](https://www.phoronix.com/news/Ladybird-Browser-Alpha), [Hackaday 2026-11-24](https://hackaday.com/2026/11/24/the-ladybird-browser-reaches-alpha/), [gHacks 2026-11-27](https://www.ghacks.net/2026/11/27/ladybird-browser-enters-alpha-bringing-a-fourth-independent-engine-to-the-web/), [GitHub releases](https://github.com/LadybirdBrowser/ladybird/releases)
- February 2026: Ladybird began moving parts of the codebase to Rust. LibJS was the first target, translated with heavy use of Claude Code and Codex under human direction, while C++ work continues in parallel. — [The Register 2026-02-23](https://www.theregister.com/software/2026/02/23/ladybird-indie-web-browser-flutters-toward-rust/4657323), [daily.dev](https://daily.dev/posts/ladybird-adopts-rust-with-help-from-ai-6gztaagw7)
- Conflicting claims: byteiota says Rust became mandatory across the codebase as of April 2026 and that style/layout was substantially ported to Rust. This contradicts The Register and daily.dev, which describe C++ as primary. — [byteiota](https://byteiota.com/ladybird-browser-goes-full-rust-ua-spoofing-chrome-2026/), [byteiota](https://byteiota.com/ladybird-browser-nears-alpha-rust-engine-and-private-browsing/)
- **[unverified, training knowledge]** In August 2024 Ladybird had announced Swift as its planned successor language. The 2026 Rust move implies that plan was dropped, but I found no primary statement in this pass.

### Inferences
- Ladybird does not affect dsurf's engine choice: it is not Chromium, has no Windows build, and is alpha-quality. Its Rust/AI-translation story is relevant mainly as precedent and marketing context.

### Gaps
- No primary ladybird.org post was fetched for the alpha or the current C++/Rust ratio.

## cef-rs (`cef` crate) and Tauri's CEF runtime

### Takeaway
tauri-apps/cef-rs is actively maintained and tracks CEF closely. The `cef` crate is at 158.0.0+158.0.6 (27 Nov 2026), with releases every few days in November. It supports Windows, Linux and macOS on x86_64 and ARM64, is dual MIT/Apache-2.0 licensed, and ships helper tools (`export-cef-dir`, `bundle-cef-app`, `download-cef`). It is the base of Tauri 3's alpha `tauri-runtime-cef`, which exposes both Chrome and Alloy runtime styles. At least one Rust browser, Riptide, already uses it as a daily driver. This validates dsurf's plan, with caveats about the Windows sandbox and binary size.

### Cited Findings
- README: "Use CEF in Rust". Platforms are Linux, macOS and Windows on x86_64 and ARM64. Cross-compiling to Windows from Linux works via cargo-xwin and needs Clang 19+. Tools:
  - `export-cef-dir` installs shared CEF binaries, for example to `~/.local/share/cef`.
  - `bundle-cef-app` makes a macOS .app, or a Windows manifest and a renamed `bootstrap.exe` with the `sandbox` feature.
  - `download-cef`, `get-latest`, `update-bindings`, `sys`.
  - `NIX_CEF_BINARY` for Nix on Linux.
  - Example: `cefsimple`.
  - License MIT/Apache-2.0. About 502 stars and 94 forks. About 10 open issues and 10 open PRs.
  - Windows bundles don't copy resources, which are linked into the exe.
  — [GitHub tauri-apps/cef-rs](https://github.com/tauri-apps/cef-rs)
- Releases (all November 2026):
  - cef-v158.0.0 (+158.0.6), 27 Nov, marked Latest. It fixes a deadlock in the message router single-query-cancel path (#504) and copies shared textures before accelerated-paint callbacks return.
  - cef-v156.7.0 (+156.0.31), 19 Nov.
  - cef-v156.6.0 (+156.0.30), 16 Nov.
  - download-cef v3.0.1, 15 Nov.
  - Companion crates `cef-dll-sys` and `export-cef-dir` are versioned in lockstep.
  — [cef-rs releases](https://github.com/tauri-apps/cef-rs/releases)
- Versioning scheme: crate `MAJOR.x.y+CEF_VERSION`, for example `156.7.0+156.0.31`. A riptide CI PR maps CEF 156.0.31 to Chromium 156.0.8078.100. Other cadence points: 156.3.0 (1 Nov), 156.4.0 (8 Nov), 154.5.0+154.0.34 (around Oct 13). — [riptide PR #204](https://github.com/joshzcold/riptide/pull/204), [riptide issue #9](https://github.com/joshzcold/riptide/issues/9), [MediaFlick-Desktop PR #376](https://github.com/phob/MediaFlick-Desktop/pull/376)
- lib.rs shows a stale 151.8.0+151.3.24 dated 23 Aug 2026, so don't rely on it. — [lib.rs cef](https://lib.rs/crates/cef)
- Tauri CEF runtime (`tauri-runtime-cef`):
  - New in Tauri 3.0 alpha and not available in Tauri 2.0. Its APIs may change.
  - Desktop only (Windows, macOS, Linux). Mobile keeps wry.
  - Per-browser `RuntimeStyle::Chrome` or `RuntimeStyle::Alloy` via `browser_runtime_style`. Defaults assume Chrome style. Alloy lacks Chrome UI, the accelerator table and the media picker.
  - Multiwebview via `WebviewBuilderCefExt` (behind `unstable`).
  - **Windows sandbox is currently off regardless of policy**, because Chromium M138+ requires Chromium's own toolchain for the sandbox broker.
  - The Linux AppImage sandbox may be dropped where unprivileged user namespaces are restricted.
  - CEF popups are separate browsers.
  - Bundled locale is en-US only.
  - Bundles are hundreds of MB larger than wry, and the app uses more memory.
  - First build downloads about 1 GB of CEF binaries and needs CMake and Ninja on Windows and macOS.
  - Enabled with `#[tauri_runtime_cef::cef_entry_point]` on `main` plus `tauri::Builder::runtime(Cef::default())`.
  — [Tauri v3 docs: CEF](https://v3.tauri.app/develop/cef/)
- tauri-runtime-cef 3.0.0-alpha.0 appeared around 13 Sep 2026. Alpha.6 adds windowless browsers with an app-provided render handler, checks `cef_api_hash` instead of crashing, and pins `cef`/`cef-dll-sys` =154.5.0. One third-party source says alpha.7 exists (unconfirmed). — [crates.io versions](https://crates.io/crates/tauri-runtime-cef/versions), [GitHub release alpha.6](https://github.com/tauri-apps/tauri/releases/tag/tauri-runtime-cef-v3.0.0-alpha.6), [Tauri v3 webview runtime docs](https://v3.tauri.app/develop/webview-runtime/)
- Users of the `cef` crate:
  - **Riptide** (joshzcold/riptide) is a keyboard-driven, vim-style browser "built on CEF through the `cef` crate (cef-rs), with everything else in Rust".
    - Features: tabs, split views, command line, Lua plugins, Chrome MV3 extensions, EasyList ad/tracker blocking, Widevine CDM permission.
    - Platforms: Linux X11 primary; macOS Apple Silicon used daily; Windows only CI-checked.
    - License GPL-3.0-or-later. About 7 stars. "Usable day to day, but expect rough edges".
    — [GitHub joshzcold/riptide](https://github.com/joshzcold/riptide)
  - **MediaFlick-Desktop** tracks `cef` via Renovate. — [PR #376](https://github.com/phob/MediaFlick-Desktop/pull/376)
  - The OpenClaw (arcforgelabs) issues plan a move to Tauri 3 + tauri-runtime-cef. These are a single project's planning notes. — [openclaw #21](https://github.com/arcforgelabs/openclaw/issues/21)

### Inferences
- Riptide shows that Chrome MV3 extensions, ad blocking, tabs and splits on top of the `cef` crate are feasible for a single developer. It is the closest prior art to dsurf (Rust + cef-rs + custom UI). Its GPL license means dsurf can study it but not copy code unless dsurf is also GPL.
- To support extensions and Chrome features properly, dsurf will likely want Chrome runtime style. The Tauri docs confirm Chrome style is selectable per browser with CEF 154+, while Alloy lacks Chrome UI pieces.
- The Windows sandbox caveat (M138+) applies to any non-Chromium-toolchain build, so it likely affects raw cef-rs users too. This is a security consideration for an AI-agent browser on Windows. Verify against cef-rs issues and the CEF forum.
- CEF/Chromium RAM baseline is that of Chrome itself. "Low RAM" in dsurf must come from process-model flags (process-per-site, renderer limits), tab discarding/freezing, and a lean UI layer, not from the engine.
- Crate versions move every few days, so pin exact versions (`=158.0.0`), as tauri-runtime-cef does.

### Gaps
- The cef-rs README does not document Chrome vs Alloy style or a list of known issues. I did not review the issue tracker in detail.
- No cef-rs RAM benchmarks were found.

## Other Rust Chromium/CEF/WebView browsers and shells

### Takeaway
Rust "browsers" with traction remain rare. Riptide (cef-rs) is the only verified active Rust-on-CEF browser found. Verso (Servo) is dead. Tauri 3 + CEF is emerging for apps rather than browsers. No high-star Rust Chromium browser was found.

### Cited Findings
- Riptide: see the previous section. — [GitHub joshzcold/riptide](https://github.com/joshzcold/riptide)
- Tauri 3 CEF runtime makes "Tauri apps that ship their own Chromium" possible, for example the OpenClaw plan. — [openclaw #20](https://github.com/arcforgelabs/openclaw/issues/20), [Tauri v3 CEF docs](https://v3.tauri.app/develop/cef/)

### Inferences
- **[unverified, training knowledge]** The Zen browser (dsurf's UI inspiration) is a Firefox/Gecko fork in C++/JS, not Rust. Other well-known projects (for example "Gosub", a Rust engine in early stages; various wry demo browsers) had little traction as of mid-2026. I did not verify their late-2026 status.

### Gaps
- I did not search GitHub systematically for "rust browser cef" or "wry browser" by stars, because of the tool-call budget.

## Rust CDP and WebDriver libraries

### Takeaway
chromiumoxide (async, tokio, generated full-CDP types) is the de facto Rust CDP client: v0.9.1 (Feb 2026), about 681k downloads/month, still receiving commits in April 2026, with a busy fork lineage (spider_chromiumoxide_*). headless_chrome (sync, Puppeteer-like) is still maintained at 1.0.21–1.0.22. fantoccini (0.22.x) and thirtyfour (0.37.5, Aug 2026) are WebDriver clients, not CDP. For dsurf, which embeds CEF, CDP can be reached over CEF's remote-debugging port, or in-process through CEF's DevTools message API.

### Cited Findings
- chromiumoxide releases: 0.9.1 (25 Feb 2026), 0.9.0 (20 Feb 2026), 0.8.0 (28 Nov 2025), 0.7.0 (Aug 2024). Last commit seen 3 Apr 2026 (PR #313). About 681k downloads/month, used by 235 crates. A high-level async API over the DevTools Protocol. — [lib.rs chromiumoxide](https://lib.rs/crates/chromiumoxide), [GitHub mattsse/chromiumoxide](https://github.com/mattsse/chromiumoxide)
- Spider forks: `spider_chromiumoxide_types` and related crates. — [lib.rs](https://lib.rs/crates/spider_chromiumoxide_types)
- headless_chrome: docs.rs 1.0.21 (2026-02-03). Socket.dev reports 1.0.22. It is a Puppeteer-style CDP library. — [docs.rs](https://docs.rs/crate/headless_chrome/latest), [socket.dev](https://socket.dev/cargo/package/headless-chrome)
- thirtyfour: 0.37.5 (12 Aug 2026), 0.37.4 (23 Jul 2026). MSRV 1.88. Sources conflict on whether it still uses fantoccini as its backend (from 0.29) or later removed it. — [lib.rs thirtyfour](https://lib.rs/crates/thirtyfour), [thirtyfour releases](https://github.com/stevepryde/thirtyfour/releases)
- fantoccini: 0.22.1 per a September 2026 comparison post (secondary source). — [pistack.xyz](https://www.pistack.xyz/posts/2026-09-16-rust-web-scraping-libraries-scraper-fantoccini-thirtyfour/)

### Inferences
- chromiumoxide's `chromiumoxide_cdp` generated types are reusable even if dsurf sends CDP in-process through CEF (`CefBrowserHost::SendDevToolsMessage` / `AddDevToolsMessageObserver`, **[training knowledge]**). Using them avoids an open debugging port, which is a security plus for an agent browser.
- No Rust crate with confirmed WebDriver BiDi support was found.

### Gaps
- No 2026 chromiumoxide release after 0.9.1 was confirmed. The CDP protocol revision it pins was not checked.
- BiDi support in Rust crates is unknown.

## adblock-rust and rmcp

### Takeaway
Brave's `adblock` crate is MPL-2.0 (file-level copyleft, compatible with proprietary or permissive projects if modified MPL files stay open), actively released (0.12.x in 2026) and vendored even by Firefox. rmcp, the official Rust MCP SDK at modelcontextprotocol/rust-sdk, is on a 3.x line (docs.rs up to 3.10.0) targeting the 2026-07-28 MCP spec.

### Cited Findings
- `adblock` crate (repo brave/adblock-rust) is licensed MPL-2.0. It "powers Brave's native adblocker". — [lib.rs adblock](https://lib.rs/crates/adblock), [Debian copyright](https://metadata.ftp-master.debian.org/changelogs/main/r/rust-adblock/stable_copyright)
- Versions: lib.rs shows 0.12.1 (8 Jan 2026). docs.rs "latest" shows 0.12.5, date unconfirmed. — [lib.rs](https://lib.rs/crates/adblock), [docs.rs latest](https://docs.rs/crate/adblock/latest/source/)
- Firefox 149 vendors `third_party/rust/adblock`. — [Debian sources firefox 149](https://sources.debian.org/src/firefox/149.0-1/third_party/rust/adblock/README.md)
- rmcp: the 3.0.1 README calls itself the official Rust SDK for MCP. docs.rs indexes 3.0.0 through 3.10.0. It targets the 2026-07-28 MCP spec. Features include `#[tool]`/`#[prompt]` macros, OAuth (`auth`), elicitation, and Streamable HTTP client and server transports. — [docs.rs rmcp 3.0.1](https://docs.rs/crate/rmcp/3.0.1/source/README.md), [docs.rs rmcp 3.10.0](https://docs.rs/crate/rmcp/3.10.0), [docs.rs rmcp](https://docs.rs/crate/rmcp)
- `rust-mcp-sdk` 2.0.0 is a separate, unofficial crate that also targets the 2026-07-28 spec. — [docs.rs rust-mcp-sdk](https://docs.rs/crate/rust-mcp-sdk/2.0.0)

### Inferences
- Both crates are viable dsurf dependencies. The `adblock` crate handles network rules at the CEF request-handler level, while cosmetic filtering needs injected CSS/JS. rmcp lets dsurf expose browser tools to external agents or consume MCP servers.

### Gaps
- Exact latest adblock and rmcp versions and dates were not confirmed on crates.io.

## WebView2/wry as a low-RAM Chromium option

### Takeaway
WebView2 (via wry or the `webview2-com` crates) gives a Chromium engine without shipping about 200+ MB of binaries, and shares the system Evergreen runtime. RAM is still Chromium-class per process group, and Microsoft's own guidance is to reuse instances and lower memory targets. It is Windows-only (wry uses WebKitGTK on Linux and WKWebView on macOS, so a cross-platform wry browser is not Chromium everywhere). Extension support and Chrome-level browser features are limited compared with CEF Chrome style.

### Cited Findings
- WebView2 process model: each process group has a single browser process tied to one user data folder, plus renderers, GPU, audio and other helpers. — [MS Learn: process model](https://learn.microsoft.com/en-IE/microsoft-edge/webview2/concepts/process-model)
- Memory grows with each WebView2 instance. Microsoft recommends reusing instances, and setting `MemoryUsageTargetLevel` to Low on inactive WebViews. — [MS Learn: performance](https://learn.microsoft.com/microsoft-edge/webview2/concepts/performance)
- A Microsoft staff answer (July 2026) says multiple WebView2 processes and their memory use are expected. — [MS Q&A](https://learn.microsoft.com/en-us/answers/a/12737586)
- Tauri docs: the CEF runtime produces bundles hundreds of MB larger than wry and uses more memory. That comparison is against system webviews. — [Tauri v3 CEF docs](https://v3.tauri.app/develop/cef/)
- **[unverified, training knowledge]**
  - WebView2 has had `AreBrowserExtensionsEnabled` plus `CoreWebView2Profile.AddBrowserExtensionAsync` (unpacked extensions only, no Chrome Web Store install, partial API coverage) since about 2023.
  - Multiple profiles exist via `CreateCoreWebView2ControllerOptions.ProfileName`.
  - WebView2 instances sharing one environment and user-data folder share a browser process.
  - wry exposes some of this, for example browser extensions and incognito, on Windows only.
  - No access to Chrome's internal UI pages, sync or Web Store.

### Inferences
- WebView2 could be lighter on disk and possibly slightly lighter in RAM by sharing the runtime with Edge-based apps. However, it ties dsurf to Windows and to Microsoft's update cadence and feature gating. It also loses CEF Chrome-style features: MV3 extension store, full CDP via a remote port, and control of Chromium flags. For a cross-platform, low-RAM, Chromium agent browser, CEF with aggressive process and tab management remains the better fit. WebView2 is a possible Windows-only "lite" fallback.
- On Linux and macOS, wry is not Chromium (it uses WebKitGTK and WKWebView), so a wry browser would be engine-inconsistent across platforms. That breaks dsurf's "Chromium-based" requirement.

### Gaps
- No 2026 official documentation on WebView2 extension support was fetched. I found no RAM benchmarks comparing WebView2, CEF and Chrome with the same tab set.
