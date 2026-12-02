# Phase 2: lean core (2026-12-01)

## Built

| Item | Where | Verified |
|---|---|---|
| **Shields network blocking** (adblock-rust 0.13, Standard / Aggressive / Off per site, security-endpoint allowlist, stats) | `crates/dsurf-shields` | 16 unit tests; real lists test (`--ignored`); in-Chromium selftest on Linux + Windows |
| **Filter list updater** (9 default lists, runtime download, ETag/If-Modified-Since, 24 h freshness, HTML-error-page guard, compiled `engine.dat` cache) | `dsurf-shields::updater` | tests + live run: 9/9 lists in 2.4 s; cold start from cache 4 ms; 3.7 µs per check |
| **Cosmetic filtering** (site-specific `##` hide rules injected at main-frame load start) | `dsurf-shields`, `dsurf-engine-cef` | selftest checks `.ad-banner` computes `display:none` |
| **Agent lite mode** (block images, media, fonts in agent tabs) | `dsurf-engine-cef` | code path shared with Shields hook |
| **RAM governor** (Active → Hidden → Frozen 2 min → Asleep 10 min; pressure levels 75/85/92 %; protections: audio, unsaved form, agent, split view, keep-awake) | `crates/dsurf-tabs` | 7 tests incl. driving the mock engine; runs every 30 s in the browser |
| **System memory pressure** (Linux `/proc/meminfo`, Windows `GlobalMemoryStatusEx`) | `dsurf-tabs::sysmem` | tests on both OSes |
| **Session restore** (debounced save 2 s after changes, atomic file, restored tabs come back asleep, only active tab loads) | `dsurf-tabs::session`, `Engine::restore_tab` | tests + conformance check + Windows kill/restart test |
| **Chromium feature cuts** (Gemini Nano / Optimization Guide models; spare renderer on < 8 GB RAM) | `crates/dsurf` | verified merged into CEF's own `--disable-features` and passed to child processes |
| **Navigation rewrites**: tracking-parameter stripping (`utm_*`, `fbclid`, `gclid`, …) and De-AMP | `dsurf-shields::rewrite` | 3 tests; selftest checks `?id=7&utm_source=…&fbclid=…` commits as `?id=7` |
| **Governor page probe** (audio playing / edited form via DevTools, before the freeze deadline) | `dsurf-tabs::probe`, `crates/dsurf` | 3 tests; selftest edits an input and the probe flags the tab |
| **Agent snapshot** (Phase 4 groundwork): accessibility tree → outline with refs → backend DOM node ids | `crates/dsurf-agent` | 3 tests; selftest snapshots the test page and resolves a ref with `DOM.resolveNode` |
| **Benchmark script** | `tools/bench-windows.ps1` | see results below |
| **CI job running the CEF selftest** (Linux under xvfb, Windows sandboxed) | `.github/workflows/ci.yml` | YAML validated; **not yet run on GitHub** |

Conformance suite is now 11 checks (added `restore_tab_is_lazy`). `dsurf --selftest`
passes on Linux and Windows (sandbox Enabled) including the Shields end-to-end checks.

## Bugs found and fixed

1. **Profiles were not persisting.** Chrome-style CEF requires profile
   directories to be *direct* children of `root_cache_path`; `Profiles/Default`
   failed silently and CEF fell back to an in-memory profile. Now
   `User Data/<dir>`; verified `Default/Network/Cookies` on disk.
2. **Linux startup abort "close symbol missing".** New dependencies put
   `libc.so.6` before `libcef.so` in NEEDED; Chromium's `close` interposer then
   cannot find the real `close`. `crates/dsurf/build.rs` declares `cef` first.
3. Windows-only lint error (`forbid` vs local `allow(unsafe_code)`).
4. CEF's `AudioHandler` would *capture* audio (muting tabs), so audio
   protection is a caller-supplied flag for now.

## RAM results

### Single ad-heavy page (one sample)

timesofindia.indiatimes.com, 30 s after launch, Windows, private working set:

| Browser | MB | Processes |
|---|---:|---:|
| dsurf, Shields on | 497 | 7 |
| dsurf, Shields off | 1,483 | 40 |
| Chrome 158 | 1,103 | 30 |

Each blocked cross-site ad iframe also avoids a whole renderer process.

### Benchmark (tools/bench-windows.ps1)

2026-12-01, Windows, 2 samples (median), 30 s after launch, live pages, debug
dsurf build. Private working set summed over each browser's process tree.

| Page | dsurf (Shields on) | dsurf (Shields off) | Chrome 158 | Edge |
|---|---:|---:|---:|---:|
| example.com (minimal) | 152 MB / 7 procs | 143 MB / 7 | 239 MB / 11 | 287 MB / 11 |
| Wikipedia article (ad-free) | 228 MB / 7 | 209 MB / 7 | 263 MB / 10 | 284 MB / 11 |
| Times of India (ad-heavy) | **508 MB / 7** | 1,332 MB / 25 | 1,523 MB / 38 | 1,407 MB / 29 |

Against PLAN.md §3 targets:

- Cold start ≤ 0.9× Chrome: **0.64×** (152 vs 239). Met.
- Ad-free parity ≤ 1.0× Chrome: **0.87×** (228 vs 263). Met.
- Ad-heavy ≤ 0.75× Chrome: **0.33×** (508 vs 1,523). Met, by a wide margin.
- Shields' own cost on ad-free pages: about +10–20 MB (compiled engine plus
  checks), paid back many times on any page with ads.

Caveats: live pages (ads rotate), two samples, Chrome/Edge with fresh
profiles (first-run component work inflates them slightly). Part of dsurf's
lower baseline is that CEF lacks some Chrome background services. Multi-tab
targets (10/30 tabs) need the Phase 3 tab UI to measure.

## Not done / next

- Generic cosmetic filters and **scriptlets** (YouTube ads, anti-adblock):
  need uBO/Brave scriptlet resources and renderer-side class/id discovery.
- Shields UI (sidebar shield, per-site panel, element picker): Phase 3 UI.
- HTTPS-upgrade, debouncing, De-AMP, query-parameter stripping (PLAN §3b).
- Replayed pages (WPR) for deterministic benchmarks; CI regression gate.
