<div align="center">

<img src="crates/dsurf-branding/assets/icon-256.png" width="96" alt="dsurf logo">

# dsurf

**A calm, fast browser that gets out of your way.**

[![Release](https://img.shields.io/github/v/release/Dhanuzh/dsurf?label=release&color=7c83ff&style=flat-square)](https://github.com/Dhanuzh/dsurf/releases/latest)
[![CI](https://img.shields.io/github/actions/workflow/status/Dhanuzh/dsurf/ci.yml?branch=main&label=CI&style=flat-square)](https://github.com/Dhanuzh/dsurf/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-MPL--2.0-4aa3df?style=flat-square)](LICENSE)

**[⬇ Download for Windows](https://github.com/Dhanuzh/dsurf/releases/latest)** &nbsp;·&nbsp; [Install](#install) &nbsp;·&nbsp; [Features](#features) &nbsp;·&nbsp; [Shortcuts](#shortcuts) &nbsp;·&nbsp; [Build](#build-from-source)

<br>

<img src="docs/screenshots/main.png" alt="dsurf with its sidebar and a page" width="900">

</div>

<br>

- **Room for the page.** Tabs, address and spaces live in a slim sidebar.
- **Quiet.** Ads, trackers and cookie banners are blocked before the page sees them.
- **Always awake.** Background tabs keep running, so meetings and chats don't go silent.
- **Yours.** No account, no telemetry. Your data stays on your computer.

About 8 MB to download. Written in Rust, with the web engine Windows already has.

## Install

**Windows 10 and 11**

1. Get the `setup.exe` from **[Releases](https://github.com/Dhanuzh/dsurf/releases/latest)** and run it. No admin rights needed.
2. Windows may say *"Windows protected your PC"*, because releases are not signed yet ([in progress](CODE_SIGNING.md)). Click **More info → Run anyway**.
3. Bring your bookmarks and history along in **Settings › Import Data**.

dsurf updates itself and checks each download first. You can turn that off in **Settings › About**.

<details>
<summary><b>Without an installer, or on Linux</b></summary>
<br>

**Windows, no installer:** take the `.zip` from Releases and run `dsurf.exe` from any folder.

**Linux (x86_64, early preview):** pages work, but in-page shortcuts, the agent's page control and some popups do not yet. Needs `libwebkit2gtk-4.1-0`.

```sh
sudo apt install ./dsurf_<version>_amd64.deb   # or: tar xzf dsurf-<version>-linux-x86_64.tar.gz
```

Your profile is in `%LOCALAPPDATA%\dsurf` (Windows) or `~/.config/dsurf` (Linux). Updates leave it alone.

</details>

## Features

| | |
|---|---|
| 🧭 **Browse** | Spaces (lock one with Windows Hello), pinned tabs, folders in folders · split view with up to four pages · pick several tabs and act on all · undo for what you close or delete · Alt+click to peek at a link · reader view that can read aloud |
| 🔎 **Find** | One bar (`Ctrl+L`) for tabs, history, bookmarks, saved tabs, page notes and commands · everything of yours in one search, also by related words · words in any open tab · your own Tab searches for any site · paste a list of links to open them all |
| 🛡️ **Private and safe** | uBlock Origin lists · a warning before dangerous and lookalike sites · secure connection first · forget a site in one step · separate profiles · private windows · hide any element for good |
| 🧩 **Extend** | Chrome Web Store extensions (Windows) · restyle any site with colours, fonts, dark mode or your own script · make a site an app |
| 🛠️ **Build** | A space linked to your code folder · errors of local sites counted · click what is broken and dcode-ai gets it · before and after · local servers |
| 📝 **Notes and tasks** | Markdown notes you own · notes that come back with their page · tasks in plain words ("call Anna tomorrow 3pm") · focus timer · highlights that stay on the page · a part of a page shown on its tab, or watched for changes |
| 📅 **Meetings** | Your calendar in the sidebar · a reminder with a Join button · a note with title, time and people · quiet during calls |
| 📦 **Keep** | Articles to read offline · Save a set of tabs and reopen it in one click · encrypted weekly backup, checked after each run |
| ✨ **Ask** | An AI agent that reads the page or does the task, and stops to ask first · one switch turns all AI off |

<table>
<tr>
<td width="50%"><img src="docs/screenshots/notes.png" alt="Notes: a Markdown note with its toolbar"></td>
<td width="50%"><img src="docs/screenshots/tasks.png" alt="Tasks due today"></td>
</tr>
<tr>
<td align="center"><sub><b>Notes</b>, plain Markdown files you own</sub></td>
<td align="center"><sub><b>Tasks</b>, written the way you say them</sub></td>
</tr>
</table>
<sub>Screenshots use sample data.</sub>

## The agent

Open it with `Ctrl+Shift+E`. **Ask** answers from the page and changes nothing. **Do it** works in the tab for you.

It always asks before it buys, sends, deletes, signs up, leaves the task's sites or types personal data. It never types into password fields.

Use the model you like: Claude, OpenAI, OpenRouter, Gemini, or a local one with Ollama or LM Studio. Keys stay in your system's keychain.

<details>
<summary><b>Connect other tools (MCP, dcode-ai)</b></summary>
<br>

- **Let another agent use dsurf:** `dsurf-mcp` is a stdio MCP server, e.g. `claude mcp add dsurf -- /path/to/dsurf-mcp`. Nothing happens until you allow it. It gets its own window and profile and cannot see your tabs.
- **Give dsurf's agent more tools:** list MCP servers in `<profile>/mcp-servers.json` (`{"servers": {"name": {"command": "...", "args": [...]}}}`). Every call asks you first.
- **[dcode-ai](https://github.com/Dhanuzh/dcode-ai):** its `browser` tool finds a running dsurf by itself. You can also pick *dcode-ai* as the agent panel's engine, with no API key in dsurf. Link a space to a code folder (right-click the space) to work on a project from both sides.
- **Saved logins:** command bar → "Save a login for this site". The agent can fill it in after you approve; the model never sees the password.

</details>

## Shortcuts

| Action | Keys | Action | Keys |
|---|---|---|---|
| Search or address | `Ctrl+L` | Command bar | `Ctrl+K` |
| New tab | `Ctrl+T` | Reopen closed tab | `Ctrl+Shift+T` |
| Hide the sidebar | `Ctrl+S` | Go to space 1–10 | `Alt+1` … `Alt+0` |
| Split view | `Ctrl+Alt+G` | Reader view | `Ctrl+Alt+R` |
| Pick several tabs | `Ctrl+click`, `Shift+click` | Close the picked tabs | `Delete` |
| Notes, tasks, focus | `Ctrl+Alt+N` | Agent | `Ctrl+Shift+E` |

See them all, and change any, in **Settings › Keyboard Shortcuts**. They follow [Zen Browser](https://zen-browser.app).

## Privacy

No telemetry, no account, no dsurf server. Every connection dsurf makes by itself, such as blocking lists, updates and search suggestions, is listed in [PRIVACY.md](PRIVACY.md). Security issue? See [SECURITY.md](SECURITY.md).

## Build from source

```sh
cargo test                     # quick tests, no browser needed
cargo build -p dsurf           # → target/debug/dsurf
target/debug/dsurf --selftest  # drives the real browser
```

<details>
<summary><b>What you need, and where things are</b></summary>
<br>

**Windows:** the VS 2022 C++ tools. **Linux:** `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libsoup-3.0-dev`, `libdbus-1-dev`. `cargo xtask package` makes the release zip or tar.gz, `cargo xtask deb` the `.deb`.

The interface is Svelte 5 + TypeScript in `crates/dsurf/web` (`npm run build` → `crates/dsurf/ui/gen`).

| Crate | What it does |
|---|---|
| `dsurf` | The browser itself: interface, commands, agent host |
| `dsurf-engine` | The one boundary to the web view, with its tests |
| `dsurf-engine-tauri` · `dsurf-engine-mock` | Real web views (Tauri 2, WebView2) · a fake one for tests |
| `dsurf-shields` | Ad and tracker blocking |
| `dsurf-tabs` | Spaces, tabs, history, bookmarks, session |
| `dsurf-import` | Reads other browsers' data |
| `dsurf-agent` · `dsurf-llm` · `dsurf-mcp` | Agent and its safety rules · model clients · MCP bridge |
| `dsurf-branding` · `xtask` | Name and icons · packaging |

More: [CHANGELOG](CHANGELOG.md) · [design](DESIGN_SYSTEM.md) · [plan](IMPLEMENTATION_PLAN.md) · [speed](docs/perf.md)

</details>

## Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org) (application in progress; releases are unsigned until then). What is signed, team roles and privacy: [Code signing policy](CODE_SIGNING.md).

## Credits and license

dsurf is free and open source under [MPL-2.0](LICENSE).

Built on [Tauri](https://tauri.app), [WebView2](https://developer.microsoft.com/microsoft-edge/webview2), [WebKitGTK](https://webkitgtk.org) and [adblock-rust](https://github.com/brave/adblock-rust). The importer, look, Start page sky and extension verifier come from [Zephium](https://github.com/zephium-browser/Zephium) (MPL-2.0). Also [Mozilla Readability](https://github.com/mozilla/readability) (Apache-2.0), [Phosphor Icons](https://phosphoricons.com) (MIT) and [Inter](https://rsms.me/inter/) (OFL).
