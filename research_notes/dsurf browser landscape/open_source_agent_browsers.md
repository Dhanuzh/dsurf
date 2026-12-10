# Open-Source AI Agent Browsers & Browser-Agent Frameworks (as of Nov 30, 2026)

Scope: technical deep-dive for "dsurf" (open-source, Chromium-based, low-RAM, Zen-style AI agent browser in Rust). Research done 2026-11-30. Star counts are from GitHub pages fetched that day. Several sources are vendor self-reports or third-party aggregators, and those are flagged below.

## 1. BrowserOS (browseros-ai/BrowserOS): fork mechanics, agent architecture, maintainability

### Takeaway
BrowserOS is an AGPL-3.0 Chromium fork (on Chromium 151.0.7922.137, built on top of ungoogled-chromium) from Felafax, Inc. It has about 14.5k stars and 4.6k commits. It keeps its Chromium changes as file-mirrored patches plus ordered "series" patches, driven by a Python CLI (setup → apply → build → package → sign). Its 2026 product, "BrowserOS neo", has repositioned toward being a local MCP endpoint that external coding agents (Claude Code, Codex, Cursor, etc.) drive. The agent layer is TypeScript/React plus a Rust backend, not deep C++ changes.

### Cited Findings
- About 14.5k stars, 1.6k forks, 63 watchers, 4,627 commits on main, 90 open issues, 92 open PRs. The Releases section was not visible on the page. — [GitHub BrowserOS](https://github.com/browseros-ai/BrowserOS)
- License AGPL-3.0. Copyright "© 2026 Felafax, Inc.", "Built with ❤️ from San Francisco". It credits "Chromium and ungoogled-chromium" as its base. — [GitHub BrowserOS](https://github.com/browseros-ai/BrowserOS); [README raw](https://raw.githubusercontent.com/browseros-ai/BrowserOS/main/README.md)
- The build is "Based on Chromium 151.0.7922.137". A `CHROMIUM_VERSION` file stores MAJOR/MINOR/BUILD/PATCH, and a `BASE_COMMIT` file pins the Chromium commit. — [packages/browseros](https://github.com/browseros-ai/BrowserOS/tree/main/packages/browseros)
- Layout of `packages/browseros/`:
  - `build/`: Python CLI, with modules for setup, patches, apply, extract, feature, package, sign, ota, and resources.
  - `chromium_patches/`: per-file patches mirroring the Chromium tree (e.g. `chrome/browser/`, `components/`), plus a `.features.yaml` "canonical patch feature registry" that groups and validates patches by feature.
  - `chromium_files/`: wholly new files added to the tree.
  - `series_patches/`: ordered patches applied in sequence.
  - `resources/`: icons, signing material, macOS entitlements.
  - `tools/bpatch` (or `tools/patch`): patch CLI.
  - Also `docker/`, plus `pyproject.toml` and `uv.lock`.
  — [packages/browseros](https://github.com/browseros-ai/BrowserOS/tree/main/packages/browseros)
- Patch workflow: edit the Chromium tree, run `browseros extract` to produce patches, put them in the mirrored directory, then `apply` and `build`. Upgrading Chromium means bumping `CHROMIUM_VERSION` and `BASE_COMMIT` and resolving conflicts. Prerequisites are about 100 GB disk, Python 3.12+, Xcode, clang, or VS2022. macOS designated requirements are pinned to the Team ID so Keychain access survives updates. — [packages/browseros](https://github.com/browseros-ai/BrowserOS/tree/main/packages/browseros)
- The neo app is "TypeScript, React, Rust", and the browser is "C++, Python". It runs locally at `127.0.0.1`. MCP clients get one-click connect: Claude Code, Codex, Cursor, OpenCode, Antigravity, VS Code, and Zed. Claude Desktop uses a one-file extension, and other clients use the endpoint URL. — [README raw](https://raw.githubusercontent.com/browseros-ai/BrowserOS/main/README.md)
- neo features:
  - parallel agents, each in its own tab group
  - live step viewing and replay
  - hand-off to the human when a login is needed
  - pages read "as short text rather than screenshots"
  - sessions, screenshots, and history stay local; anonymous telemetry excludes URLs and content and can be turned off
  — [README raw](https://raw.githubusercontent.com/browseros-ai/BrowserOS/main/README.md)
- Third-party write-ups say the agent code lives in `packages/browseros-agent/` (TypeScript/Bun), with a newer Rust backend ("claw-server") exposing the MCP endpoint. They describe neo as the agent-drives-browser product, while the original BrowserOS was a human browser with an agent in the new tab. **Unverified**: these sources disagree on directory names. — [hysenlabs](https://hysenlabs.com/projects/browseros-ai-browseros); [straw-dog guide](https://www.straw-dog.com/en/articles/browseros-985839104-guide); [toolworthy](https://www.toolworthy.ai/tool/browseros-neo)
- Local models: the docs describe adding Ollama as a provider, with CORS enabled (`OLLAMA_ORIGINS`) and a larger context. The docs also state that local LLMs "are not yet powerful enough for Agent Mode". The README cites "53+ browser automation tools" (older README snapshot). — [BrowserOS Ollama docs](https://docs.browseros.com/local-LLMs/ollama); [local models](https://docs.browseros.com/features/local-models); [PromptQuorum review](https://www.promptquorum.com/power-local-llm/browseros-review)

### Inferences
- The fork is maintained with the same patch-queue approach as ungoogled-chromium (patch files plus a version pin plus a Python tool). The `.features.yaml` registry lets them group, enable, and validate patches per feature, which is a good idea for dsurf. Because the agent logic lives outside C++ (a TS or Rust server talking to the browser over CDP/MCP), the C++ patch surface stays small, which keeps rebases tractable for a small team. dsurf should copy this split: thin Chromium patches, with the agent runtime as a separate Rust process.
- Chromium 151 in BrowserOS versus Helium on 158 in Nov 2026 suggests BrowserOS's published README lags upstream by several milestones (or the README is stale). Either way, it indicates that tracking Chromium's 4-week cadence is hard even for a funded startup.
- AGPL-3.0 means dsurf cannot copy BrowserOS code into a permissively licensed project. Patterns and ideas are fine.

### Gaps
- Exact team size and funding (contributors list did not render), release cadence and dates, and the precise number of patches/LOC could not be retrieved.
- The detailed MCP tool list and the internal extension-vs-native control path (CDP vs custom Mojo APIs) were not confirmed from primary docs.

## 2. Browser-agent frameworks: perception, action model, caching, benchmarks

### Takeaway
The field has converged on CDP-direct control (browser-use dropped Playwright in Aug 2025, and Stagehand v3 went CDP-native) plus a compact text representation: either an accessibility-tree snapshot with per-snapshot refs, or an indexed interactive-element list. Vision/coordinates is used as a fallback, or as the primary mode for CUA-style models. Caching of resolved actions with LLM-based self-healing (Stagehand) is the main determinism technique. WebVoyager is saturated (~99%). Online-Mind2Web and WebArena are the more discriminating benchmarks, and the top Online-Mind2Web scores are vendor self-reports with their own judges.

### Cited Findings
**browser-use (Python, MIT)**
- About 122.4k stars, 13.7k forks, 11,104 commits. Install examples pin `browser-use==1.0.10`. Self-description: "The model, a REPL and CDP. That's the whole agent." The agent writes Python in a persistent REPL using browser-harness helpers and raw CDP, built on Pydantic AI. — [GitHub browser-use](https://github.com/browser-use/browser-use)
- Actions are Python calls (`click(41)` on indexed elements, `new_tab`, `js`, `type_secret`, `upload_file`, `solve_captcha`). Custom tools go through `@tools.action`. An "ultrafast" mode acts on accessibility-tree ids. A skills directory and `browser-use skill install` exist. An optional judge grades runs and records "gotchas" for future agents. — [GitHub browser-use](https://github.com/browser-use/browser-use)
- Models: default `bu-4.0` (`-mini` for simple tasks, `-pro` the most capable), plus OpenAI, Anthropic, Google, and Ollama via a compatible base URL. — [GitHub browser-use](https://github.com/browser-use/browser-use)
- Moved to "100% CDP-based, no Playwright dependencies" on 2025-08-19 (v0.6.0, via `cdp-use`), for speed and direct control. — [browser-use changelog](https://browser-use.com/changelog/19-8-2025); [blog: Leaving Playwright for CDP](https://browser-use.com/posts/playwright-to-cdp); [Scrapfly](https://scrapfly.io/blog/posts/browser-use-vs-playwright)
- Security: `allowed_domains`, `prohibited_domains`, `block_ip_addresses`, explicitly described as "A guard for an aligned model, not a sandbox". `sensitive_data` is redacted from outputs, but model-written Python can still read it. The local CDP port is unauthenticated. — [GitHub browser-use](https://github.com/browser-use/browser-use)

**Stagehand (Browserbase, TS, MIT)**
- About 26.2k stars. A Go install pins `v4.0.0`. Primitives are `act`, `extract`, `observe` (plus an agent mode in the docs). Perception uses "hybrid accessibility-tree trimming". If no model is set, the Model Gateway picks the cheapest model per action. — [GitHub stagehand](https://github.com/browserbase/stagehand)
- v3 dropped the Playwright dependency for CDP-native control. Browserbase claims ~44% faster, especially on iframe and shadow-root interactions. — [Browserbase blog](https://browserbase.com/blog/stagehand-playwright-evolution-browser-automation); [DEV comparison](https://dev.to/stevengonsalvez/browser-tools-for-ai-agents-part-2-the-framework-wars-browser-use-stagehand-skyvern-4gn)
- Caching: repeated identical `act()` calls return instantly with no LLM tokens (server-side cache on Browserbase, local `cacheDir`). `selfHeal` defaults to true, and on cache failure it re-invokes the LLM, re-resolves, and re-caches. — [Stagehand act() docs](https://docs.stagehand.dev/v3/references/act); [Deterministic Agent Scripts](https://docs.stagehand.dev/v3/best-practices/deterministic-agent); [Stagehand class ref](https://docs.stagehand.dev/v3/references/stagehand)

**Playwright MCP (Microsoft)**
- The default perception is an accessibility-tree snapshot. Every exposed node gets a ref (`ref=e5`), and frame elements get prefixed refs (`f1e12`). Refs are valid only until the page changes. A stale ref returns "Ref <ref> not found in the current page snapshot. Try capturing new snapshot." — [Playwright MCP snapshots](https://playwright.dev/mcp/snapshots)
- Anecdote: a login form measured 587 chars as a trimmed snapshot versus 144,962 chars as a full Playwright snapshot. This is a single, non-official measurement. — [parallel-playwright-mcp issue #123](https://github.com/tgrunnagle/parallel-playwright-mcp/issues/123)

**Chrome DevTools MCP (Google)**
- About 59.9k stars, Apache-2.0, 1,715 commits. Uses Puppeteer and "automatically wait[s] for action results". `--slim` exposes a reduced tool set for basic tasks. CrUX lookups and usage statistics are on by default and can be opted out of. — [GitHub chrome-devtools-mcp](https://github.com/ChromeDevTools/chrome-devtools-mcp)
- Positioning: Playwright MCP drives the browser, while Chrome DevTools MCP debugs it (network, console, performance). — [State of Browser Use, May 2026](https://michaellivs.com/blog/state-of-browser-use-2026/)

**Nanobrowser (Chrome extension, Apache-2.0)**
- About 14.4k stars, 402 commits. Built with WXT plus Puppeteer over `chrome.debugger`. Each element gets an ID ("If the page changes, an old ID stops working"). Before acting it checks visibility, stability, enabled state, and occlusion. Screenshots are optional for vision models. Local models via Ollama or LM Studio (recommends Qwen3.8 27B, ≥16k context). — [GitHub nanobrowser](https://github.com/nanobrowser/nanobrowser)
- Security: Ask mode by default (pauses before submit, send, delete, or upload), per-site Allow/Ask/Block, payments and passwords handed to the user, page text treated as information rather than orders. — [GitHub nanobrowser](https://github.com/nanobrowser/nanobrowser)

**Other projects (from a secondary survey, May 2026)**
- Skyvern: vision-first, AGPL plus commercial; 64.4% on WebBench (5,750 tasks). Magnitude: vision-first, pixel coordinates, Apache-2.0. Notte: structured natural-language page maps. ABP (Agent Browser Protocol): freezes JS and rendering between steps to get a stable state. "Code mode" (Browsemode): scans the page into a typed catalog, then the model writes one JS block. Also listed: Steel.dev (Apache-2.0), Obscura (Rust, Apache-2.0, ~30 MB RAM vs 200+ MB for headless Chrome, as claimed), HyperAgent, LaVague, Agent-E, Agent-TARS, OpenManus. — [State of Browser Use, May 2026](https://michaellivs.com/blog/state-of-browser-use-2026/)

**Benchmarks** (Steel aggregator, last updated Oct 11, 2026; mostly self-reported)
- **WebVoyager**: browser-control (Fable 5) 99.19% (2026-06); Alumnium 98.5%; H Company Surfer 2 97.1%; Magnitude 93.9%; Browser Use 89.1% (Dec 2024); Operator 87%; Skyvern 2.0 85.85%; Project Mariner 83.5%. — [Steel leaderboard](https://leaderboard.steel.dev/results/)
- **Online-Mind2Web**: Browser Use Cloud (bu-max) 97.0% (2026-03-25, self-graded by its own agentic judge, after Claude Code looped 20 cycles against its eval CLI); GPT-5.4 Native Computer Use 93.0%; ABP + Claude Opus 4.6 90.53%; TinyFish 90.0%; CUAWright + GPT-5.5 89.4% (MSR, 2026-10); UI-TARS-2 88.2%; ChatGPT Atlas Agent Mode 71.0%; Gemini 2.5 Computer Use 69.0%; Stagehand (Gemini 2.5 CU) 65.0%; Operator 61.3%. — [Steel leaderboard](https://leaderboard.steel.dev/results/); [browser-use blog](https://browser-use.com/posts/online-mind2web-benchmark); [State of Browser Use](https://michaellivs.com/blog/state-of-browser-use-2026/)
  - Conflicting data point: another Steel snippet lists Stagehand (Sonnet 4.5) at 55% on Online-Mind2Web. — [search snippet via Steel](https://leaderboard.steel.dev/results/)
- **WebArena**: WebTactix (DeepSeek v3.2) 74.3% (unverified); OpAgent 71.6%; ColorBrowserAgent 71.2%; Claude Code + GBOX MCP 68.0%; IBM CUGA 61.7%; Operator 58.1%. — [Steel leaderboard](https://leaderboard.steel.dev/results/)
- **BrowseComp** (a research and search benchmark more than a GUI one): GPT-5.6 Sol Ultra 92.2%; GPT-6 Astra 91.5%; Kimi K3 91.2%; Claude Opus 5 90.8%; Gemini 3.1 Pro 85.9%; Claude Sonnet 5 84.7%. — [Steel leaderboard](https://leaderboard.steel.dev/results/)
- Caveats: WebVoyager is called "saturated and likely benchmaxxed". "An Illusion of Progress?" (Xue et al., COLM 2025) found frontier agents complete only ~30% of real tasks. ClawBench (153 live-site write tasks) shows the best model at 33.3%. — [State of Browser Use](https://michaellivs.com/blog/state-of-browser-use-2026/)

### Inferences
- The winning stacks pair a strong frontier model with a text-first page representation (a11y or DOM refs) plus a screenshot or vision fallback. Pure-vision agents (Surfer, UI-TARS, CUA models) are competitive on WebVoyager and Online-Mind2Web, but they cost more tokens per step.
- For dsurf, the Rust agent runtime should speak CDP directly (no Playwright or Puppeteer layer, following both browser-use and Stagehand). It should emit an a11y-tree snapshot with snapshot-scoped refs (Playwright MCP style, `f<frame>e<n>` for iframes), include actionability checks (Nanobrowser), and cache resolved actions with self-heal (Stagehand).
- Exposing an MCP server (like BrowserOS neo, Playwright MCP, and DevTools MCP) is now table stakes. External coding agents are a major driver.

### Gaps
- Primary-source detail for Skyvern, Agent-E, LaVague, Steel browser, and Browserbase internals was not fetched in this pass. Only the secondary survey covers them.
- No WebDriver BiDi adoption data was found for agent frameworks.
- chrome-devtools-mcp `take_snapshot` uid semantics and Vercel agent-browser were not confirmed.
- Independent (non-vendor) Online-Mind2Web results for 2026 were not found.

## 3. Agent design best practices (element refs, token reduction, iframes/shadow DOM, settle, recovery, parallelism, replay)

### Takeaway
The practices visible across projects are:
- Snapshot-scoped refs that fail loudly when stale, and force a re-snapshot
- Trimming the a11y tree to relevant or interactive nodes, which can cut size by orders of magnitude
- Frame-prefixed refs for iframes
- Actionability checks and auto-wait before acting
- Freezing or stabilizing the page between steps
- Running parallel agents in isolated tab groups
- Recording live steps for replay, with cached actions for deterministic re-runs

### Cited Findings
- Refs: per-snapshot and invalidated on page change, with frame-prefixed refs for iframes. — [Playwright MCP snapshots](https://playwright.dev/mcp/snapshots). IDs invalidated on page change, with visibility, stability, enabled, and occlusion checks before action. — [Nanobrowser](https://github.com/nanobrowser/nanobrowser)
- Token reduction: "hybrid accessibility-tree trimming". — [Stagehand](https://github.com/browserbase/stagehand). Trimmed vs full snapshot measured at 587 vs 144,962 chars (anecdotal). — [issue #123](https://github.com/tgrunnagle/parallel-playwright-mcp/issues/123). DevTools MCP `--slim` reduces the tool surface, which saves tool-schema tokens. — [chrome-devtools-mcp](https://github.com/ChromeDevTools/chrome-devtools-mcp)
- Shadow DOM and iframes: Stagehand v3's CDP rewrite specifically sped up iframe and shadow-root interactions (~44%). — [Browserbase blog](https://browserbase.com/blog/stagehand-playwright-evolution-browser-automation)
- Page settle: ABP freezes JS and rendering between steps. — [State of Browser Use](https://michaellivs.com/blog/state-of-browser-use-2026/). DevTools MCP auto-waits for action results via Puppeteer. — [chrome-devtools-mcp](https://github.com/ChromeDevTools/chrome-devtools-mcp)
- Recovery and learning: the browser-use judge records "gotchas" for future runs. — [browser-use](https://github.com/browser-use/browser-use). Stagehand self-heal re-resolves failed cached actions. — [Stagehand docs](https://docs.stagehand.dev/v3/references/act)
- Parallel and multi-tab: BrowserOS neo runs parallel agents in their own tab groups. — [README](https://raw.githubusercontent.com/browseros-ai/BrowserOS/main/README.md). Browser-use supports `new_tab` and `keep_alive` sessions. — [browser-use](https://github.com/browser-use/browser-use)
- Record and replay: neo offers live step view and replay. — [README](https://raw.githubusercontent.com/browseros-ai/BrowserOS/main/README.md). Stagehand converts agent runs into deterministic scripts and caches them. — [Deterministic Agent Scripts](https://docs.stagehand.dev/v3/best-practices/deterministic-agent)

### Inferences
- In a Chromium fork, dsurf can do things CDP-only tools cannot: compute the trimmed a11y tree natively in C++ or the browser process (cheaper than serializing via CDP), freeze rendering and timers between steps natively (the ABP idea), and give each agent its own lightweight tab group or profile.
- Canvas-heavy pages still need a screenshot or vision fallback. No text-based approach covers them.

### Gaps
- No quantitative comparison of diff-based snapshots (sending only changes between steps) was found.
- Canvas handling specifics were not found in primary sources.

## 4. Security approaches

### Takeaway
Open-source agents mostly rely on soft guards: domain allow/deny lists, ask-before-sensitive-action modes, and human hand-off for credentials. browser-use explicitly says these are not a sandbox. The strongest published designs are Google's Chrome architecture (User Alignment Critic plus Agent Origin Sets) and DeepMind's CaMeL (privileged/quarantined LLMs with capability and taint tracking). The literature favors programmatic, deterministic boundaries over LLM-judged ones.

### Cited Findings
- **Google Chrome (Dec 8, 2025)**:
  - The User Alignment Critic is a separate Gemini model that vets each proposed action after planning. It sees only action metadata, not page content, so it resists injection. If it rejects an action, it returns feedback so the planner can revise.
  - Agent Origin Sets extend same-origin policy and Site Isolation. They define read-only origins (content from iframes outside the set is invisible to the model) and act-on origins.
  - A deterministic check restricts model-generated URLs to known public ones, to block exfiltration.
  — [Google blog](https://blog.google/security/architecting-security-for-agentic/); [9to5Google](https://9to5google.com/2025/12/08/gemini-chrome-agentic-security/); [The Register](https://www.theregister.com/2025/12/09/google_fortifies_chrome_ai_with/)
- **CaMeL (DeepMind, arXiv 2503.18813)**:
  - A privileged LLM turns the trusted user request into code.
  - A quarantined LLM parses untrusted data and has no tool access.
  - A custom interpreter tracks capabilities (provenance and allowed readers) and propagates taint.
  - Results: 77% of AgentDojo tasks with provable security, versus 84% undefended. Reference code is at google-research/camel-prompt-injection.
  — [arXiv](https://arxiv.org/abs/2503.18813); [Simon Willison](https://simonwillison.net/2025/Apr/11/camel/). Multi-agent extension: [Can CaMeLs Talk? (arXiv 2610.05640)](https://arxiv.org/pdf/2610.05640)
- **Open-source practice**:
  - browser-use domain lists are "a guard … not a sandbox"; it recommends a container or VM. — [browser-use](https://github.com/browser-use/browser-use)
  - Nanobrowser offers Ask mode, per-site rules, and hand-off for payments and passwords. — [Nanobrowser](https://github.com/nanobrowser/nanobrowser)
  - BrowserOS hands login to the human. — [README](https://raw.githubusercontent.com/browseros-ai/BrowserOS/main/README.md)
- **Threat data (secondary survey)**:
  - Google threat intel saw a +32% relative increase in malicious indirect prompt injection (IPI) content, Nov 2025 to Feb 2026.
  - Unit 42 reported the first large-scale in-the-wild IPI in March 2026.
  - OpenAI shipped ChatGPT Lockdown Mode on Feb 13, 2026.
  - OWASP ranks prompt injection #1 for 2026.
  - A Nov 2025 arXiv paper found programmatic safety boundaries beat LLM-judged ones.
  — [State of Browser Use](https://michaellivs.com/blog/state-of-browser-use-2026/)

### Inferences
- A Chromium fork is the right place to enforce Origin-Set-style policy natively, in the browser process, where the agent cannot bypass it. dsurf could combine:
  - per-task origin allowlists enforced in C++ or the network layer
  - a metadata-only critic (it can be a small local model)
  - CaMeL-style separation, where untrusted page text never flows into tool arguments without being tagged
  - human-in-the-loop for submit, pay, or credential actions
- Unauthenticated localhost CDP or MCP ports (as flagged by browser-use) are a real risk. dsurf's MCP endpoint should require a token.

### Gaps
- No open-source browser agent with a production CaMeL implementation was found.
- The rollout status of Chrome's critic after Dec 2025 is unknown.

## 5. Model choice for browser/computer use (2026)

### Takeaway
By late 2026, Anthropic (Opus 4.8, Opus 5, Fable 5, Sonnet 5) and OpenAI (GPT-5.4 native CU, GPT-5.6, GPT-6) lead the computer-use benchmarks, with Alibaba Qwen3.8-Max and Xiaomi MiMo competitive on OSWorld. Small and local models are viable only for routine or simple steps. BrowserOS docs say local LLMs are not yet good enough for Agent Mode, though Nanobrowser recommends Qwen3.8 27B locally.

### Cited Findings
- **OSWorld v1**: Qwen3.8-Max 86.1%; Claude Mythos Preview 85.4%; Claude Fable 5 85.0%; Claude Opus 4.8 83.4%; Claude Sonnet 5 81.2%; MiMo-V2.6-Flash 80.8%; GPT-5.4 75.0%. — [Steel leaderboard](https://leaderboard.steel.dev/results/)
- **OSWorld 2.0**: Claude Fable 5.1 77.9% (2026-09); Simular Sai 73.0%; GPT-6 Astra 72.6%; Claude Opus 5 70.6%; GPT-6.1 Sol 70.5%; Gemini 4 Argon 69.2%. — [Steel leaderboard](https://leaderboard.steel.dev/results/)
- **Online-Mind2Web model-native entries**: GPT-5.4 Native CU 93.0%; Gemini 2.5 Computer Use 69.0% (Oct 2025). — [Steel leaderboard](https://leaderboard.steel.dev/results/)
- **Cheap and tiered models**:
  - Stagehand's Model Gateway picks the cheapest model per action by default, and its examples use `openai/gpt-5.4-mini`. — [Stagehand](https://github.com/browserbase/stagehand)
  - browser-use recommends `bu-4.0-mini` for simple tasks and says small models can reach high success on easier tasks. — [browser-use](https://github.com/browser-use/browser-use)
  - The Browserbase Model Gateway gives one key across OpenAI, Anthropic, and Gemini CU. — [State of Browser Use](https://michaellivs.com/blog/state-of-browser-use-2026/)
- **Local models**: BrowserOS says local LLMs are "not yet powerful enough for Agent Mode". — [BrowserOS docs](https://docs.browseros.com/features/local-models). Nanobrowser recommends Qwen3.8 27B with ≥16k context. — [Nanobrowser](https://github.com/nanobrowser/nanobrowser). Alibaba's open Wuying-Browser-Agent-27B scores 80.6% on WebVoyager and 66.7% on Online-Mind2Web. — [Steel leaderboard](https://leaderboard.steel.dev/results/); [arXiv 2608.17319](https://arxiv.org/pdf/2608.17319)

### Inferences
- A tiered design fits dsurf:
  - a local ~27B or smaller model for extraction, summaries, and cached or replayed steps
  - a frontier model (Claude or GPT) for planning and novel navigation
  - a cache/replay layer so repeated tasks do not hit the LLM at all
- The ~27B local models score ~67% on Online-Mind2Web versus ~90%+ for frontier models.

### Gaps
- Per-task dollar costs and per-token pricing for 2026 CU models were not retrieved. Check vendor pricing pages.
- The benchmark-chart values for browser-use Benchmark v2 were not extractable.

## 6. Other open-source Chromium forks (maintenance approach and team size)

### Takeaway
Nearly all privacy forks share a patch-queue model rooted in ungoogled-chromium, and they actively trade patches with each other (Cromite, Bromite, Inox, Iridium, Brave). Small-team forks either track upstream closely (Helium on Chromium 158, Nov 2026) or fall far behind (Thorium reportedly stuck on 138). This is the main risk for a solo or small dsurf team.

### Cited Findings
- **Helium (imputnet)**:
  - about 23.2k stars, 4,187 commits, GPL-3.0 for its own code (BSD-3 for imported ungoogled code), still "in beta"
  - patches sorted by vendor (Inox, Debian, Bromite, Iridium, Brave); build files `flags.gn`, `deps.ini`, domain substitution and pruning lists; a separate chromium-tarballs repo
  - a custom uBlock Origin fork; self-hostable services
  - macOS, Linux, and Windows
  — [GitHub Helium](https://github.com/imputnet/helium)
  - The Nov 2026 changelog shows a merge to ungoogled-chromium 158.0.8127.36. — [Releasebot Helium](https://releasebot.io/updates/imputnet/helium). An earlier review saw 0.18.1 on Chromium 154. — [oss-tanbou](https://oss-tanbou.dev/en/oss/imputnet-helium)
- **ungoogled-chromium**: the common upstream and "reference point" for privacy forks. — [browsers.to](https://browsers.to/articles/best-chromium-browsers)
- **Cromite**: its own set of 100+ patches (telemetry, permissions, anti-fingerprinting). The patches flow into other forks, for example a Jan 2026 Supermium issue proposing to adopt them. — [Supermium issue #1752](https://github.com/win32ss/supermium/issues/1752); [OpenReplay](https://blog.openreplay.com/interesting-chromium-forks/)
- **Thorium**: performance fork (one main maintainer, Alex313031). Its patch inventory credits Cromite and ungoogled-chromium. It is reportedly stuck on Chromium 138 since Feb 2026, per a secondary source. — [Thorium PATCHES.md](https://github.com/Alex313031/Thorium/blob/main/docs/PATCHES.md); [browsers.to](https://browsers.to/articles/best-chromium-browsers)
- **Supermium**: targets legacy Windows, keeps Manifest V2 (full uBlock Origin), and backports security patches. — [browsers.to](https://browsers.to/articles/best-chromium-browsers); [Supermium issue](https://github.com/win32ss/supermium/issues/1752)

### Inferences
- For dsurf: build on top of ungoogled-chromium (as Helium and BrowserOS do) to inherit de-Googling and pruning for free. Keep the custom patch set minimal and feature-tagged (BrowserOS `.features.yaml`). Automate rebases in CI. Plan for roughly 100 GB of source and very long builds per platform.
- Thorium's lag is the cautionary example for a single-maintainer fork.
- For "low-RAM", Chromium's process model dominates memory, and the patch-based forks offer no RAM wins by themselves. Obscura's claimed 30 MB versus 200+ MB is for a non-Chromium Rust engine.

### Gaps
- Exact maintainer counts for Helium, Cromite (believed to be mainly a single maintainer, uazo; unverified), ungoogled-chromium, and Supermium were not retrieved.
- Thorium's current version was not verified from a primary source.
