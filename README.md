<div align="center">

<img src="crates/dsurf-branding/assets/icon-256.png" width="96" alt="dsurf logo">

# dsurf

**A calm, fast browser with a vertical sidebar, built-in ad blocking, Chrome extensions and an AI agent that keeps you in the loop.**

System web view (WebView2) · written in Rust · 22 MB · Windows (Linux preview) · open source (MPL-2.0)

[![Release](https://img.shields.io/github/v/release/Dhanuzh/dsurf?label=release&color=7c83ff)](https://github.com/Dhanuzh/dsurf/releases/latest)
[![CI](https://github.com/Dhanuzh/dsurf/actions/workflows/ci.yml/badge.svg)](https://github.com/Dhanuzh/dsurf/actions/workflows/ci.yml)
[![License: MPL-2.0](https://img.shields.io/badge/license-MPL--2.0-4aa3df)](LICENSE)
[![Platforms](https://img.shields.io/badge/platforms-Windows%20%7C%20Linux-3fb68b)](#install)

[**Download**](https://github.com/Dhanuzh/dsurf/releases/latest) · [Features](#features) · [Extensions](#chrome-extensions) · [Install](#install) · [Build from source](#build-from-source) · [Privacy](PRIVACY.md)

<br>

<img src="docs/screenshots/main.png" alt="dsurf with the sidebar, tabs and a page" width="900">

</div>

---

## Why dsurf

- **Pages get the whole window.** Tabs, the address and your spaces live in a slim sidebar, not across the top.
- **Quiet by default.** A graphite interface with no loud colours, and ads, trackers and cookie banners blocked before pages load them.
- **Help when you ask for it.** An agent can read the page or do a task, and it stops to ask before anything that matters.
- **Your extensions come along.** Install Chrome Web Store extensions straight from a link (Windows).
- **Yours.** No account, no telemetry; your data stays on your computer.

## Features

<table>
<tr>
<td width="50%" valign="top">

### Browse
- **Spaces** with their own colours, icons and profiles
- **Essentials**, pinned tabs, folders and live (RSS) folders
- **Split view**: drag a tab onto the page, up to four panes
- **Glance**: Alt+click a link to preview it
- **Command bar** (`Ctrl+K`): tabs, history, bookmarks, commands
- **Start page** in every new tab, over a dithered sky: search that suggests open tabs, history, bookmarks and dsurf places right under the field, quick actions, frequent sites and widgets (Today, Notes, Recent, Focus & Work) you can hide and reorder, or a Calm layout with just the time and three glanceable chips
- **Chrome extensions** (Windows): press *Add to dsurf* on the Web Store or paste its link; popups open from the address row
- **Compact mode**, hover **bookmarks bar**, reader view

</td>
<td width="50%" valign="top">

### Stay private
- **Shields**: ads, trackers, cookie banners (adblock-rust + uBlock Origin lists)
- **Zap** any element you never want to see
- **Profiles** with separate logins, history and bookmarks
- **Private windows** that forget everything
- **Boosts**: restyle any site (colours, dark mode, fonts, CSS)
- No telemetry, no account

</td>
</tr>
<tr>
<td width="50%" valign="top">

### Get help
- **Agent panel** (`Ctrl+Shift+E`): ask about the page, or let it act with your approval
- **Work** (`Ctrl+Shift+J`): describe an outcome; parallel helpers browse and leave the answer on a canvas
- **Agent Center**: running, finished and scheduled agents with pause, resume, stop and retry
- Runs on **Claude**, **OpenAI**, **OpenRouter**, **Gemini**, **Ollama**, **LM Studio** or any OpenAI-compatible server, or on **dcode-ai**
- **MCP server** so outside agents can drive an isolated window

</td>
<td width="50%" valign="top">

### Get things done
- **Notes**: Markdown files you own, with folders, tags, favourites and version history
- **Tasks** with natural dates ("call Anna tomorrow 3pm"), lists, tags, priorities, steps, repeats and a week view
- **Focus** rounds that pause distracting sites; time per site
- **Import** bookmarks, history and pinned sites from Chrome, Edge, Brave, Firefox, Zen, Arc and more
- **Share** sheet with QR code, screenshots, print and save page
- **Desktop launcher** (`Ctrl+Shift+Space`, Windows)

</td>
</tr>
</table>

## Screenshots

<table>
<tr>
<td align="center" width="50%"><img src="docs/screenshots/start.png" alt="Start page"><br><sub><b>Start page</b>: search, quick actions, frequent sites, Today, Notes, Recent and Work (sample data)</sub></td>
<td align="center" width="50%"><img src="docs/screenshots/work.png" alt="Work canvas"><br><sub><b>Work</b>: parallel helpers, their sources and the written-up answer (sample data)</sub></td>
</tr>
<tr>
<td align="center" width="50%"><img src="docs/screenshots/settings.png" alt="Import from other browsers"><br><sub><b>Settings › Import</b>: bring your bookmarks and history along</sub></td>
<td align="center" width="50%"><img src="docs/screenshots/hub.png" alt="Tasks panel" width="320"><br><sub><b>Tasks</b> with natural dates, beside the page</sub></td>
</tr>
</table>

## Install

### Windows (10 / 11, 64-bit)
1. Download **`dsurf-<version>-windows-x86_64-setup.exe`** from [Releases](https://github.com/Dhanuzh/dsurf/releases/latest) and run it (per-user, no admin rights). Or take the `.zip` and run `dsurf.exe` from any folder.
2. Releases are not code-signed yet ([in progress](CODE_SIGNING.md)), so Windows may show *"Windows protected your PC"*: click **More info → Run anyway**.

dsurf uses the Microsoft Edge WebView2 runtime that ships with Windows 10 and 11, so the download is small and the engine stays updated by Windows.

Optional: **Settings › About › Make dsurf the default browser**, and **Settings › Import Data** to bring your old browser's data.

### Linux (x86_64, preview)
The Linux build runs on WebKitGTK (`libwebkit2gtk-4.1-0`). It browses, but keyboard shortcuts inside pages, the agent's page control and some popups are not wired up on WebKitGTK yet.
```sh
sudo apt install ./dsurf_<version>_amd64.deb      # or: tar xzf dsurf-<version>-linux-x86_64.tar.gz
dsurf
```

### Update
On Windows the installed dsurf updates itself: it checks for a new release in the background, downloads the installer, checks its SHA-256 against the one GitHub publishes, and installs it when you press **Restart now** or quit dsurf. Turn it off with **Settings › About › Update automatically**; **Check for updates** there checks on demand. Your profile lives separately (`%LOCALAPPDATA%\dsurf` on Windows, `~/.config/dsurf` on Linux) and is kept.

## Chrome extensions

On Windows, dsurf runs Chrome extensions through Microsoft Edge WebView2.

1. Open the extension's page on the [Chrome Web Store](https://chromewebstore.google.com) in dsurf and press **Add to dsurf** (bottom right), or
2. paste the page's link (or the 32-letter ID) in **Settings › Extensions** and press **Add**. A few popular ones (Bitwarden, 1Password, Dark Reader, Vimium…) are one click away there.

dsurf downloads the package from Google, checks its CRX3 signature against the ID, and unpacks it into your profile. You can also add an unpacked extension folder. Extensions with a popup appear under the puzzle button in the address row; each can be switched off, opened (options) or removed. Every profile keeps its own extensions; private windows run none. Extensions that need APIs WebView2 lacks may not work.

## Keyboard shortcuts

dsurf uses [Zen Browser](https://zen-browser.app)'s keymap, with Firefox's defaults where Zen keeps them.

| Action | Keys | | Action | Keys |
|---|---|---|---|---|
| Address / search | `Ctrl+L` | | Command bar | `Ctrl+K` |
| New tab (Start page) | `Ctrl+T` | | Reopen closed tab | `Ctrl+Shift+T` |
| Compact mode | `Ctrl+S` | | Show sidebar (compact) | `Ctrl+Alt+S` |
| Space 1 … 10 | `Alt+1` … `Alt+0` | | Next / previous space | `Ctrl+Alt+→ / ←` |
| Split: grid / vertical / horizontal | `Ctrl+Alt+G / V / H` | | Unsplit | `Ctrl+Alt+U` |
| Split view on / off | `Ctrl+Shift+S` | | Close unpinned tabs | `Ctrl+Shift+K` |
| Pin / unpin tab | `Ctrl+Shift+D` | | Bookmark page | `Ctrl+D` |
| Copy URL | `Ctrl+Shift+C` | | Copy URL as Markdown | `Ctrl+Alt+Shift+C` |
| Glance to a full tab | `Ctrl+O` | | Little window | `Alt+L` |
| Library | `Alt+Shift+L` | | Downloads | `Ctrl+J` |
| New window | `Ctrl+N`, `Ctrl+Shift+N` | | Private window | `Ctrl+Shift+P` |
| Bookmarks bar | `Ctrl+Shift+B` | | Boost this site | `Ctrl+Alt+B` |
| Agent panel | `Ctrl+Shift+E` | | Work canvas | `Ctrl+Shift+J` |
| Notes, tasks & focus | `Ctrl+Alt+N` | | Reader view | `Ctrl+Alt+R` |
| Developer tools | `F12`, `Ctrl+Shift+I` | | Settings | `Ctrl+,` |

Every shortcut can be changed in **Settings › Keyboard Shortcuts**.

## The agent

#### Agent

Open with `Ctrl+Shift+E` (or the sparkle button in the sidebar): a chat panel docked on the right, like VS Code. Tick **Background** to run a task in the isolated agent profile while you keep browsing (results land in the **Inbox**), or pick **Hourly/Daily/Weekly** to schedule it. A task that succeeded before on the same site is replayed from the action cache with no model calls. On Windows the API key is kept in Credential Manager. **Ask** answers from the current page (read-only). **Do it** lets the agent operate the tab; leaving the task's sites, high-risk clicks (buy, pay, delete, send, sign up…) and typing personal data that did not come from your request always need your approval, and password fields are never typed into. Page text is sent to the model as untrusted data. Needs a model: an Anthropic key (`ANTHROPIC_API_KEY`, or paste one in the panel; default model `claude-opus-5-5`), or choose OpenAI, OpenRouter, Gemini, Ollama, LM Studio or any OpenAI-compatible server in Settings › AI Agent. Keys are kept in the OS keychain. The **Agent Center** lists running, finished and scheduled agents with pause, resume, stop and retry.

#### dsurf + dcode-ai

The two work together in both directions, without a debug port:

- **dcode-ai drives dsurf.** When dsurf is running, dcode-ai's `browser` tool uses it (found through `<config>/dsurf/running.json`; from WSL too). It connects with `dsurf-mcp --relay` to the owner-only control socket and sends page-level DevTools commands (`cdp.attach` / `cdp.send`, events pushed back). Cookie, target and browser-level methods are refused. You allow dcode-ai once, at the doorbell; it works in the isolated agent window, or in your own tab with `/browser dsurf tab` after you approve.
- **The agent panel runs on dcode-ai.** Pick *dcode-ai* in the panel's engine menu, or press *Use dcode-ai* on the setup card. dsurf starts `dcode-ai acp` (on Windows, `dcode-ai.exe`, else through WSL; change it with `"dcode_command"` in `agent.json`) with a panel token. dcode-ai then uses your Claude plan, Copilot or a local model, with no API key in dsurf, and its browser tool follows your current tab. dcode-ai's tool approvals show as the panel's approval card. *New chat* starts a new dcode-ai session.

#### Outside tools and saved logins

- **Outside MCP tools:** list servers in `<profile>/mcp-servers.json` (`{"servers": {"name": {"command": "...", "args": [...], "env": {}}}}`); the agent sees their tools as `mcp__name__tool`, and every call asks you first.
- **Saved logins:** palette → "Save a login for this site". The agent's `fill_login` tool types it after you approve; the model never sees the password. Stored in Windows Credential Manager / Linux Secret Service (owner-only file if none is running).

#### Developer probe

`dsurf --probe-url=URL --probe-js=EXPR [--probe-wait=15] [--shields=off] [--user-data-dir=DIR]` loads one page with Shields and prints the expression's value, e.g. to check YouTube's `ytInitialPlayerResponse.adPlacements` is stripped.

#### MCP

`dsurf-mcp` (shipped in the bundle) is a stdio MCP server that drives a running dsurf, e.g. `claude mcp add dsurf -- /path/to/dsurf-mcp`. The first call rings a doorbell in dsurf's sidebar; nothing happens until you allow the client. MCP clients work in a separate agent window with the isolated agent profile and cannot see your tabs. The socket is a per-user named pipe (Windows) or `$XDG_RUNTIME_DIR/dsurf/control.sock` (Linux).

## Build from source

```sh
cargo test                        # fast: mock engine and the portable crates
cargo run -p dsurf-app -- demo    # scripted session on the mock engine

cargo build -p dsurf              # the browser (target/debug/dsurf)
target/debug/dsurf --selftest     # conformance + Shields + UI checks in the real web view
target/debug/dsurf --url=https://example.com      # no --url: restore last session
cargo xtask bundle --release      # target/bundle-release: dsurf + dsurf-mcp
cargo xtask package               # release zip (Windows) / tar.gz (Linux)
cargo xtask deb                   # Linux .deb
```

Windows needs the VS 2022 C++ tools. Linux needs `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libsoup-3.0-dev` and `libdbus-1-dev`. On WSL keep the build directory on the Linux filesystem: `CARGO_TARGET_DIR=~/.cache/dsurf-target`.

<details>
<summary><b>Project layout</b></summary>

| Crate | Purpose |
|---|---|
| `dsurf` | The browser: UI pages (`crates/dsurf/ui`), browser controller, agent host, control server. |
| `dsurf-engine` | `Engine` trait: the only boundary to the web view, plus the conformance suite. |
| `dsurf-engine-tauri` | Tauri 2 backend: one frameless window per dsurf window, a child web view per tab and per UI surface; WebView2 hooks for requests, keys, popups, menus and DevTools. |
| `dsurf-engine-mock` | Deterministic in-memory backend for tests and UI work. |
| `dsurf-shields` | Ad and tracker blocking (adblock-rust), cosmetic filters, list updater. |
| `dsurf-tabs` | Window model (spaces, pinned, split), history, bookmarks, session, RAM governor. |
| `dsurf-import` | Reads other browsers' bookmarks/history (adapted from Zephium, MPL-2.0). |
| `dsurf-agent` | Accessibility snapshot, trusted click/type, safety policy, the agent loop. |
| `dsurf-llm` | Model clients: Claude Messages API and OpenAI-compatible providers (bring your own key). |
| `dsurf-mcp` | Control-socket protocol and the `dsurf-mcp` stdio bridge. |
| `dsurf-branding` | Product identity and icons. |
| `xtask` | `cargo xtask bundle / package / deb`. |

</details>

See [IMPLEMENTATION_PLAN.md](IMPLEMENTATION_PLAN.md) for the roadmap and status, [DESIGN_SYSTEM.md](DESIGN_SYSTEM.md) for the UI's tokens and components, and [CHANGELOG.md](CHANGELOG.md).

## Privacy

dsurf has **no telemetry** and no account. Besides the sites you visit it only contacts filter-list hosts (daily), GitHub for updates, the Chrome Web Store when you add an extension, and the AI provider you choose when you use the agent. Details: [PRIVACY.md](PRIVACY.md).

## Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org) (application in progress; current releases are unsigned). Details: [CODE_SIGNING.md](CODE_SIGNING.md).

## Credits and license

dsurf is licensed under the [MPL-2.0](LICENSE). Its interface is inspired by [Zen Browser](https://zen-browser.app), Arc and [Zephium](https://github.com/zephium-browser/Zephium); it is an independent project and not affiliated with any of them.

Built on [Tauri](https://tauri.app) and the system web view ([WebView2](https://developer.microsoft.com/microsoft-edge/webview2), [WebKitGTK](https://webkitgtk.org)), with [adblock-rust](https://github.com/brave/adblock-rust), the browser importer, the look, the Start page sky (and its two pictures) and the CRX verifier from [Zephium](https://github.com/zephium-browser/Zephium) (MPL-2.0), [Mozilla Readability](https://github.com/mozilla/readability) (Apache-2.0), [Phosphor Icons](https://phosphoricons.com) (MIT) and the [Inter](https://rsms.me/inter/) typeface (OFL).
