<div align="center">

<img src="crates/dsurf-branding/assets/icon-256.png" width="88" alt="dsurf logo">

# dsurf

### A calm, fast browser that gets out of your way.

Vertical sidebar · built-in ad blocking · Chrome extensions · an AI agent that asks before it acts

[![Release](https://img.shields.io/github/v/release/Dhanuzh/dsurf?label=release&color=7c83ff&style=flat-square)](https://github.com/Dhanuzh/dsurf/releases/latest)
[![CI](https://img.shields.io/github/actions/workflow/status/Dhanuzh/dsurf/ci.yml?branch=main&label=CI&style=flat-square)](https://github.com/Dhanuzh/dsurf/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-MPL--2.0-4aa3df?style=flat-square)](LICENSE)
[![Rust](https://img.shields.io/badge/made%20with-Rust-dea584?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Platforms](https://img.shields.io/badge/Windows%20%C2%B7%20Linux-3fb68b?style=flat-square)](#install)

**[Download for Windows](https://github.com/Dhanuzh/dsurf/releases/latest)** &nbsp;·&nbsp; [Features](#features) &nbsp;·&nbsp; [Install](#install) &nbsp;·&nbsp; [Shortcuts](#keyboard-shortcuts) &nbsp;·&nbsp; [Build](#build-from-source) &nbsp;·&nbsp; [Privacy](PRIVACY.md)

<br>

<img src="docs/screenshots/main.png" alt="dsurf with the sidebar, tabs and a page" width="900">

</div>

<br>

<table>
<tr>
<td width="25%" align="center"><h3>🪟</h3><b>Roomy</b><br><sub>Tabs, address and spaces live in a slim sidebar. The page gets the window.</sub></td>
<td width="25%" align="center"><h3>🛡️</h3><b>Quiet</b><br><sub>Ads, trackers and cookie banners blocked before the page sees them.</sub></td>
<td width="25%" align="center"><h3>✨</h3><b>Helpful</b><br><sub>An agent reads the page or does the task, and stops to ask first.</sub></td>
<td width="25%" align="center"><h3>🔒</h3><b>Yours</b><br><sub>No account, no telemetry. Your data stays on your computer.</sub></td>
</tr>
</table>

Small download (about 8 MB): dsurf uses the Microsoft Edge WebView2 engine already in Windows 10 and 11, kept up to date by Windows. Written in Rust, with a Svelte interface.

## Features

<table>
<tr>
<td width="50%" valign="top">

#### 🧭 Browse
- **Spaces** with their own colours, icons and profiles
- **Essentials**, pinned tabs, folders and live (RSS) folders
- **Split view** — drag a tab onto the page, up to four panes
- **Glance** — Alt+click a link to preview it
- **Command bar** (`Ctrl+K`) — tabs, history, bookmarks, commands
- **Start page** with search, quick actions, frequent sites and widgets, or a Calm layout with just the time
- **Compact mode**, hover bookmarks bar, reader view

</td>
<td width="50%" valign="top">

#### 🛡️ Stay private
- **Shields** — adblock-rust with uBlock Origin lists
- **Zap** any element you never want to see again
- **Profiles** with separate logins, history and bookmarks
- **Private windows** that forget everything
- **Boosts** — restyle any site: colours, dark mode, fonts, CSS
- **Chrome extensions** (Windows) straight from the Web Store

</td>
</tr>
<tr>
<td width="50%" valign="top">

#### ✨ Get help
- **Agent panel** (`Ctrl+Shift+E`) — ask about the page, or let it act with your approval
- **Work** (`Ctrl+Shift+J`) — parallel helpers browse and write the answer on a canvas
- **Agent Center** — running, finished and scheduled agents
- Runs on **Claude**, **OpenAI**, **OpenRouter**, **Gemini**, **Ollama**, **LM Studio**, any OpenAI-compatible server, or **[dcode-ai](https://github.com/Dhanuzh/dcode-ai)**
- **MCP server** so outside agents can drive an isolated window

</td>
<td width="50%" valign="top">

#### ✅ Get things done
- **Notes** — Markdown files you own, with folders, tags and history
- **Tasks** with natural dates ("call Anna tomorrow 3pm"), repeats and a week view
- **Focus** rounds that pause distracting sites
- **Import** from Chrome, Edge, Brave, Firefox, Zen, Arc and more
- **Share** sheet with QR code, screenshots and print
- **Desktop launcher** (`Ctrl+Shift+Space`, Windows)

</td>
</tr>
</table>

<table>
<tr>
<td align="center" width="50%"><img src="docs/screenshots/start.png" alt="Start page"><br><sub><b>Start page</b> — search, quick actions and widgets</sub></td>
<td align="center" width="50%"><img src="docs/screenshots/work.png" alt="Work canvas"><br><sub><b>Work</b> — parallel helpers and the written-up answer</sub></td>
</tr>
<tr>
<td align="center" width="50%"><img src="docs/screenshots/settings.png" alt="Import from other browsers"><br><sub><b>Import</b> — bring your bookmarks and history along</sub></td>
<td align="center" width="50%"><img src="docs/screenshots/hub.png" alt="Tasks panel" width="320"><br><sub><b>Tasks</b> beside the page</sub></td>
</tr>
</table>
<sub>Screenshots use sample data.</sub>

## Install

**Windows 10 / 11 (64-bit)**

1. Download `dsurf-<version>-windows-x86_64-setup.exe` from **[Releases](https://github.com/Dhanuzh/dsurf/releases/latest)** and run it. It installs for your user only, no admin rights. Prefer no installer? Take the `.zip` and run `dsurf.exe` from any folder.
2. Releases are not code-signed yet ([in progress](CODE_SIGNING.md)), so Windows may say *"Windows protected your PC"*. Click **More info → Run anyway**.
3. Optional: **Settings › About › Make dsurf the default browser**, then **Settings › Import Data**.

dsurf updates itself: it downloads each new release in the background, checks its SHA-256 against GitHub's, and installs when you press **Restart now** or quit. Turn this off in **Settings › About**.

**Linux (x86_64, preview)** — runs on WebKitGTK (`libwebkit2gtk-4.1-0`). It browses, but in-page shortcuts, the agent's page control and some popups are not wired up yet.

```sh
sudo apt install ./dsurf_<version>_amd64.deb   # or: tar xzf dsurf-<version>-linux-x86_64.tar.gz
```

Your profile lives in `%LOCALAPPDATA%\dsurf` (Windows) or `~/.config/dsurf` (Linux) and survives updates.

<details>
<summary><b>🧩 Chrome extensions</b></summary>
<br>

On Windows, dsurf runs Chrome extensions through WebView2.

1. Open the extension on the [Chrome Web Store](https://chromewebstore.google.com) in dsurf and press **Add to dsurf** (bottom right), or
2. paste its link or 32-letter ID in **Settings › Extensions** and press **Add**. Bitwarden, 1Password, Dark Reader, Vimium and a few others are one click away there.

dsurf downloads the package from Google, checks its CRX3 signature against the ID and unpacks it into your profile. Unpacked folders work too. Popups open from the puzzle button in the address row. Each profile keeps its own extensions; private windows run none. Extensions that need APIs WebView2 lacks may not work.

</details>

## Keyboard shortcuts

dsurf follows [Zen Browser](https://zen-browser.app)'s keymap. Change any of them in **Settings › Keyboard Shortcuts**.

| Action | Keys | | Action | Keys |
|---|---|---|---|---|
| Address / search | `Ctrl+L` | | Command bar | `Ctrl+K` |
| New tab | `Ctrl+T` | | Reopen closed tab | `Ctrl+Shift+T` |
| Compact mode | `Ctrl+S` | | Show sidebar (compact) | `Ctrl+Alt+S` |
| Space 1 … 10 | `Alt+1` … `Alt+0` | | Next / previous space | `Ctrl+Alt+→ / ←` |
| Split: grid / vertical / horizontal | `Ctrl+Alt+G / V / H` | | Unsplit | `Ctrl+Alt+U` |
| Pin / unpin tab | `Ctrl+Shift+D` | | Bookmark page | `Ctrl+D` |
| Agent panel | `Ctrl+Shift+E` | | Work canvas | `Ctrl+Shift+J` |
| Notes, tasks & focus | `Ctrl+Alt+N` | | Reader view | `Ctrl+Alt+R` |

<details>
<summary>More shortcuts</summary>
<br>

| Action | Keys | | Action | Keys |
|---|---|---|---|---|
| Split view on / off | `Ctrl+Shift+S` | | Close unpinned tabs | `Ctrl+Shift+K` |
| Copy URL | `Ctrl+Shift+C` | | Copy URL as Markdown | `Ctrl+Alt+Shift+C` |
| Glance to a full tab | `Ctrl+O` | | Little window | `Alt+L` |
| Library | `Alt+Shift+L` | | Downloads | `Ctrl+J` |
| New window | `Ctrl+N` | | Private window | `Ctrl+Shift+P` |
| Bookmarks bar | `Ctrl+Shift+B` | | Boost this site | `Ctrl+Alt+B` |
| Developer tools | `F12`, `Ctrl+Shift+I` | | Settings | `Ctrl+,` |

</details>

## The agent

Open it with `Ctrl+Shift+E` or the sparkle button. **Ask** answers from the current page and changes nothing. **Do it** lets the agent work in the tab. Leaving the task's sites, risky clicks (buy, pay, delete, send, sign up…) and typing personal data always need your approval, and it never types into password fields. Page text goes to the model as untrusted data.

Bring your own model: an Anthropic key (default model `claude-opus-5-5`), or OpenAI, OpenRouter, Gemini, Ollama, LM Studio or any OpenAI-compatible server in **Settings › AI Agent**. Keys stay in the OS keychain. Tick **Background** to run a task in an isolated profile while you browse, or schedule it hourly, daily or weekly.

<details>
<summary><b>dsurf + dcode-ai</b></summary>
<br>

They work together in both directions, without a debug port:

- **dcode-ai drives dsurf.** dcode-ai's `browser` tool finds a running dsurf (also from WSL), connects with `dsurf-mcp --relay` to the owner-only control socket and sends page-level DevTools commands. Cookie, target and browser-level methods are refused. You allow dcode-ai once; it works in the isolated agent window, or in your own tab with `/browser dsurf tab` after you approve.
- **The agent panel runs on dcode-ai.** Pick *dcode-ai* in the panel's engine menu. dsurf starts `dcode-ai acp`, which then uses your Claude plan, Copilot or a local model — no API key in dsurf. dcode-ai's tool approvals show as the panel's approval card.

</details>

<details>
<summary><b>MCP, outside tools and saved logins</b></summary>
<br>

- **MCP server:** `dsurf-mcp` (in the bundle) is a stdio MCP server, e.g. `claude mcp add dsurf -- /path/to/dsurf-mcp`. The first call rings a doorbell in the sidebar; nothing happens until you allow it. Clients work in a separate agent window with an isolated profile and cannot see your tabs.
- **Outside MCP tools:** list servers in `<profile>/mcp-servers.json` (`{"servers": {"name": {"command": "...", "args": [...]}}}`). The agent sees them as `mcp__name__tool`, and every call asks you first.
- **Saved logins:** command bar → "Save a login for this site". The agent's `fill_login` types it after you approve; the model never sees the password.
- **Developer probe:** `dsurf --probe-url=URL --probe-js=EXPR` loads one page with Shields and prints the expression's value.

</details>

## Build from source

```sh
cargo test                     # fast: mock engine and portable crates
cargo build -p dsurf           # the browser → target/debug/dsurf
target/debug/dsurf --selftest  # conformance, Shields and UI checks in the real web view
cargo xtask package            # release zip (Windows) / tar.gz (Linux); `cargo xtask deb` for .deb
```

The interface is Svelte 5 + TypeScript in `crates/dsurf/web` (`npm run build` → `crates/dsurf/ui/gen`). Windows needs the VS 2022 C++ tools; Linux needs `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libsoup-3.0-dev` and `libdbus-1-dev`. On WSL, keep the target directory on the Linux side: `CARGO_TARGET_DIR=~/.cache/dsurf-target`.

<details>
<summary><b>Project layout</b></summary>
<br>

| Crate | Purpose |
|---|---|
| `dsurf` | The browser: UI, browser controller, agent host, control server |
| `dsurf-engine` | The `Engine` trait — the only boundary to the web view — plus its conformance suite |
| `dsurf-engine-tauri` | Tauri 2 backend: frameless windows, a web view per tab and UI surface, WebView2 hooks |
| `dsurf-engine-mock` | Deterministic in-memory backend for tests |
| `dsurf-shields` | Ad and tracker blocking, cosmetic filters, list updater |
| `dsurf-tabs` | Window model (spaces, pinned, split), history, bookmarks, session, RAM governor |
| `dsurf-import` | Reads other browsers' data (adapted from Zephium, MPL-2.0) |
| `dsurf-agent` | Accessibility snapshot, trusted click/type, safety policy, agent loop |
| `dsurf-llm` | Model clients: Claude and OpenAI-compatible providers |
| `dsurf-mcp` | Control-socket protocol and the stdio bridge |
| `dsurf-branding` · `xtask` | Product identity and icons · bundle, package, deb |

More: [IMPLEMENTATION_PLAN.md](IMPLEMENTATION_PLAN.md) · [DESIGN_SYSTEM.md](DESIGN_SYSTEM.md) · [CHANGELOG.md](CHANGELOG.md)

</details>

## Privacy

**No telemetry, no account.** Besides the sites you visit, dsurf only contacts filter-list hosts (daily), GitHub for updates, the Chrome Web Store when you add an extension, and the AI provider you pick. Details in [PRIVACY.md](PRIVACY.md). Found a security issue? See [SECURITY.md](SECURITY.md).

## Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org) (application in progress; releases are unsigned until then). What is signed, team roles and privacy: [Code signing policy](CODE_SIGNING.md).

## Credits & license

[MPL-2.0](LICENSE). The interface is inspired by [Zen Browser](https://zen-browser.app), Arc and [Zephium](https://github.com/zephium-browser/Zephium); dsurf is independent and not affiliated with any of them.

Built on [Tauri](https://tauri.app), [WebView2](https://developer.microsoft.com/microsoft-edge/webview2) and [WebKitGTK](https://webkitgtk.org), with [adblock-rust](https://github.com/brave/adblock-rust); the importer, look, Start page sky and CRX verifier from [Zephium](https://github.com/zephium-browser/Zephium) (MPL-2.0); [Mozilla Readability](https://github.com/mozilla/readability) (Apache-2.0), [Phosphor Icons](https://phosphoricons.com) (MIT) and [Inter](https://rsms.me/inter/) (OFL).

<div align="center"><br><sub>Made with 🦀 by <a href="https://github.com/Dhanuzh">Dhanuzh</a></sub></div>
