# Spike: CEF first light (2026-11-30)

Goal: before writing `dsurf-engine-cef`, prove that cef-rs builds and runs on this
machine, and check PLAN.md fork trigger #1 (Windows renderer sandbox).

Subject: cef-rs `cefsimple` example at commit `3210792` (2026-11-27),
crate `cef = 158.0.0+158.0.6`, CEF 158.0.6, Chromium 158.0.8127.89. Debug build.

## Results

| Check | Linux (WSL2 + WSLg) | Windows 11 (native MSVC) |
|---|---|---|
| Builds | yes (gcc, cmake; ~80 s after CEF download) | yes (VS 2022 MSVC 14.44, CMake, Ninja) |
| Window opens, page loads | yes | yes |
| Renderer sandbox | not checked | **ON**: renderers `Untrusted`, GPU `Low`, no `--no-sandbox` |
| RAM, 1 tab example.com, 20 s | 453 MB PSS, 11 processes | **162 MB** private WS, 8 processes |
| Chrome 158, same page, fresh profile | n/a | 241 MB private WS, 15 processes |

**Fork trigger #1 (Windows sandbox): not triggered.** The Windows sandbox path
works: the app is a `cdylib` exporting `RunWinMain`, launched by CEF's
`bootstrap.exe` (renamed to the app name by `bundle-cef-app`). dsurf must
ship this way.

**RAM:** 162 / 241 = **0.67x Chrome** at one tab, under the ≤0.9x hard target.
Caveats: single sample; Chrome's fresh profile spawns first-run and component
extension renderers that CEF lacks; network service runs at Medium integrity
in both (parity). Treat as indicative until `dsurf-bench` exists.

Linux and Windows numbers are not comparable (PSS vs private working set).

## Still open (Phase 1)

- Fork trigger #2: does close-and-recreate discarding keep back/forward
  history? Does Chrome-style CEF expose `chrome://discards`?
- AX snapshot through the in-process DevTools channel, no port.
- Linux sandbox status under WSL (user namespaces vs setuid `chrome-sandbox`).

## Reproduce

Tools: `tools/win-probe.ps1` (integrity level + private WS per process tree),
`tools/linux-pss.sh` (PSS per process).

Windows build needs VS 2022 C++ tools, CMake and Ninja on `PATH`
(`winget install Ninja-build.Ninja`), then from a cef-rs checkout:

```bat
cargo run -p export-cef-dir -- --force %USERPROFILE%\.local\share\cef
set CEF_PATH=%USERPROFILE%\.local\share\cef
cargo run --bin bundle-cef-app -- cefsimple -o bundle
powershell -ExecutionPolicy Bypass -File tools\win-probe.ps1 -Exe bundle\cefsimple.exe -ArgLine "--url=https://example.com" -Label cef
```
