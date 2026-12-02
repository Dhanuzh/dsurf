# Phase 1: CEF engine gates (2026-12-01)

`dsurf-engine-cef` implements the `Engine` trait on CEF 158 (Chromium
158.0.8127.89) via `cef = "=158.0.0"`. `dsurf --selftest` runs the full
conformance suite inside real Chromium.

## Gate results

| PLAN.md Phase 1 gate | Result |
|---|---|
| Windows renderer sandbox on (fork trigger #1) | **Pass.** dsurf.exe = CEF bootstrap.exe + dsurf.dll. Renderers `Untrusted`, GPU `Low`, no `--no-sandbox`. |
| Accessibility/DevTools through the in-process channel, no port | **Pass** (DevTools). `send_dev_tools_message` round-trips `Browser.getVersion` → `Chrome/158.0.8127.89`. `remote_debugging_port = 0`. AX snapshot itself is Phase 4 work on this channel. |
| Discard keeps back/forward history (fork trigger #2) | **Pass, emulated.** Discard destroys the browser; restore loads the current entry; moving onto earlier/later entries recreates the browser there. URLs and titles kept; per-entry scroll/form state is lost (same as Chrome discarding for most pages). |
| Blank-tab baseline vs Chrome | 157 MB (dsurf, example.com, debug) vs 241 MB (Chrome 158 fresh profile) private working set, Windows. Indicative only, single sample. |

Conformance suite (10 checks): **PASS on Linux (2.6 s) and Windows (5.4 s, sandbox Enabled).**

## Findings that shape later phases

1. **One Chrome-style BrowserView per window.** CEF aborts with
   "Cannot add multiple Chrome style BrowserViews". Multi-tab windows and
   split view therefore use **Alloy style** (`TabStyle::Alloy`), which has no
   Chrome toolbar (fine: dsurf draws its own UI) and **no Chrome extensions**.
   Options to evaluate in Phase 3: Alloy everywhere (extensions only via a
   fork, trigger #3), or Chrome style with one attached view per window and
   view swapping on tab switch (no split view). Interactive mode currently
   uses Chrome style with one tab.
2. **Views close semantics.** `close_browser` on a Views-hosted browser waits
   for the whole window. Destroy a tab's browser by detaching its BrowserView
   and dropping every reference; `on_before_close` then fires immediately.
3. **Never mutate the view tree inside `on_before_close`** (crash in
   `AddChildView` during teardown). Post a UI task instead.
4. **Same-site restore race.** Recreating a same-site browser while the old
   one is still closing can reuse the dying renderer; restore is deferred
   until `on_before_close`.
5. **DevTools replies can arrive synchronously inside
   `send_dev_tools_message`.** Register pending calls before sending, and
   handle raw messages (`on_dev_tools_message`); the parsed-result callback
   was not invoked.
6. **`api_hash` must be the very first CEF call**, before command-line
   parsing, or `cef_command_line_create` traps.

## Reproduce

```sh
# Linux / WSL
export CEF_PATH=$HOME/.local/share/cef CARGO_TARGET_DIR=~/.cache/dsurf-target
cargo xtask bundle -o ~/.cache/dsurf-bundle
cd ~/.cache/dsurf-bundle && LD_LIBRARY_PATH=$PWD ./dsurf --selftest   # DSURF_TRACE=1 for events
```

```bat
:: Windows (VS 2022 C++ tools, CMake, Ninja on PATH)
set CEF_PATH=%USERPROFILE%\.local\share\cef
cargo xtask bundle -o target\bundle
set DSURF_SELFTEST_LOG=%CD%\selftest.log
start /wait target\bundle\dsurf.exe --selftest & type selftest.log
```
