# dsurf

A Chromium-based, low-RAM browser with a Zen-style UI, built-in Shields (ad and tracker blocking), and an AI agent that keeps you in the loop. Written in Rust.

**Status: 0.1.0, first public release (pre-alpha).** Download it from [Releases](https://github.com/Dhanuzh/dsurf/releases). dsurf runs on Windows (sandboxed) and Linux with a Zen-style sidebar (spaces, Essentials, pinned tabs, folders, split view — drag a tab onto the page — Glance, compact mode, bookmarks bar, `Ctrl+K` command bar, Start page), built-in Shields (network + cosmetic blocking, scriptlets, cookie banners), Boosts and Mods, profiles with their own cookies/history/bookmarks, private windows, import from other browsers, an in-browser agent (Ask / Act, approvals, background tasks), the **Work** canvas (parallel helpers), Notes / Tasks / Focus, reader view, a desktop launcher (`Ctrl+Shift+Space`), and an MCP server for external agents. Everything is exercised by `--selftest` inside real Chromium. See [PLAN.md](PLAN.md) and [docs/zen-parity.md](docs/zen-parity.md).

## Layout

| Crate | Purpose |
|---|---|
| `dsurf-branding` | Product identity constants. Some are load-bearing (keychain name, app id). |
| `dsurf-engine` | `Engine` trait: the only boundary to Chromium, plus the conformance suite every backend must pass. |
| `dsurf-engine-mock` | Deterministic in-memory backend for tests and UI work. |
| `dsurf-engine-cef` | CEF 158 backend (`cef = "=158.0.0"`): profiles, Views windows/tabs, emulated discard with history, in-process DevTools. |
| `dsurf-shields` | Built-in blocker (adblock-rust): network + cosmetic filtering, tracking-param stripping, De-AMP, list updater. |
| `dsurf-tabs` | Window model (essentials, workspaces, pinned tabs, split view), address-field parsing and keymap, RAM governor, session save/restore. |
| `dsurf-agent` | Agent primitives: accessibility snapshot with refs, trusted click/type with hit-testing, browser-enforced safety policy, the Ask/Act loop. |
| `dsurf-import` | Reads bookmarks, history and pinned sites from Chrome, Edge, Brave, Firefox, Zen, Arc and others (adapted from Zephium, MPL-2.0). |
| `dsurf-llm` | Claude Messages API client (raw HTTP; bring your own key). |
| `dsurf-mcp` | Control-socket protocol and the `dsurf-mcp` stdio bridge for MCP clients. |
| `dsurf` | The browser: sidebar UI (`crates/dsurf/ui`), browser controller, agent host, control server. Windows: `dsurf.exe` (CEF's sandboxed bootstrap) + `dsurf.dll`. `--selftest` runs everything in Chromium. |
| `dsurf-app` | `dsurf-demo`: scripted session on the mock engine (no Chromium needed). |
| `xtask` | `cargo xtask bundle`: builds dsurf and copies the CEF runtime next to it. |

Plain `cargo build`/`cargo test` skip the CEF crates (they download ~1 GB of Chromium).

## Build

```sh
cargo test                        # fast: mock engine, no Chromium
cargo run -p dsurf-app -- demo    # scripted session on the mock engine

export CEF_PATH=$HOME/.local/share/cef   # shared CEF download (see cef-rs README)
cargo xtask bundle                # target/bundle/dsurf (+ dsurf.dll on Windows)
target/bundle/dsurf --selftest    # conformance suite inside Chromium
target/bundle/dsurf --url=https://example.com      # no --url: restore last session
target/bundle/dsurf --shields=off                  # disable blocking
target/bundle/dsurf --chrome-ui                    # old Chrome-style single-tab shell
cargo xtask package               # release tar.gz (Linux) / zip (Windows)
cargo xtask deb                   # Linux .deb
```

### Shortcuts

`Ctrl+H` history · `F2` rename tab · `Ctrl+Shift+C` copy link · `Ctrl+T` new tab · `Ctrl+L` address · `Ctrl+K` palette · `Ctrl+W` close · `Ctrl+Shift+T` reopen · `Ctrl+Tab` next tab · `Ctrl+1…9` jump · `Ctrl+Shift+S` split view · `Ctrl+Alt+C` compact mode · `Ctrl+Alt+←/→` workspaces · `Ctrl+D` pin · `Ctrl+F` find · `Ctrl+Shift+E` agent · `F12` DevTools. Ctrl/Shift-click a tab to split with it; drag tabs to reorder or onto a workspace.

### Agent

Open with `Ctrl+Shift+E` (or ✦ in the sidebar): a chat panel docked on the right, like VS Code. Tick **Background** to run a task in the isolated agent profile while you keep browsing (results land in the **Inbox**), or pick **Hourly/Daily/Weekly** to schedule it. A task that succeeded before on the same site is replayed from the action cache with no model calls. On Windows the API key is kept in Credential Manager. **Ask** answers from the current page (read-only). **Do it** lets the agent operate the tab; leaving the task's sites, high-risk clicks (buy, pay, delete, send, sign up…) and typing personal data that did not come from your request always need your approval, and password fields are never typed into. Page text is sent to the model as untrusted data. Needs an Anthropic API key (`ANTHROPIC_API_KEY`, or paste one in the panel; stored in the profile folder). Model: `claude-opus-5-5` with server-side refusal fallback.

### dsurf + dcode-ai

The two work together in both directions, without a debug port:

- **dcode-ai drives dsurf.** When dsurf is running, dcode-ai's `browser` tool uses it (found through `<config>/dsurf/running.json`; from WSL too). It connects with `dsurf-mcp --relay` to the owner-only control socket and sends page-level DevTools commands (`cdp.attach` / `cdp.send`, events pushed back). Cookie, target and browser-level methods are refused. You allow dcode-ai once, at the doorbell; it works in the isolated agent window, or in your own tab with `/browser dsurf tab` after you approve.
- **The agent panel runs on dcode-ai.** Pick *dcode-ai* in the panel's engine menu, or press *Use dcode-ai* on the setup card. dsurf starts `dcode-ai acp` (on Windows, `dcode-ai.exe`, else through WSL; change it with `"dcode_command"` in `agent.json`) with a panel token. dcode-ai then uses your Claude plan, Copilot or a local model, with no API key in dsurf, and its browser tool follows your current tab. dcode-ai's tool approvals show as the panel's approval card. *New chat* starts a new dcode-ai session.

### Outside tools and saved logins

- **Outside MCP tools:** list servers in `<profile>/mcp-servers.json` (`{"servers": {"name": {"command": "...", "args": [...], "env": {}}}}`); the agent sees their tools as `mcp__name__tool`, and every call asks you first.
- **Saved logins:** palette → "Save a login for this site". The agent's `fill_login` tool types it after you approve; the model never sees the password. Stored in Windows Credential Manager / Linux Secret Service (owner-only file if none is running).

### Developer probe

`dsurf --probe-url=URL --probe-js=EXPR [--probe-wait=15] [--shields=off] [--user-data-dir=DIR]` loads one page with Shields and prints the expression's value, e.g. to check YouTube's `ytInitialPlayerResponse.adPlacements` is stripped.

### MCP

`dsurf-mcp` (shipped in the bundle) is a stdio MCP server that drives a running dsurf, e.g. `claude mcp add dsurf -- /path/to/dsurf-mcp`. The first call rings a doorbell in dsurf's sidebar; nothing happens until you allow the client. MCP clients work in a separate agent window with the isolated agent profile and cannot see your tabs. The socket is a per-user named pipe (Windows) or `$XDG_RUNTIME_DIR/dsurf/control.sock` (Linux).

Benchmark (Windows): `powershell -ExecutionPolicy Bypass -File tools\bench-windows.ps1 -Samples 3`.

Windows needs the VS 2022 C++ tools, CMake and Ninja on `PATH`.

On WSL, keep the build directory on the Linux filesystem for speed:

```sh
CARGO_TARGET_DIR=~/.cache/dsurf-target cargo test --workspace
```

## License

[MPL-2.0](LICENSE). dsurf does not include GPL or AGPL code; ideas from other browsers are reimplemented clean-room.

## Code signing policy

See [CODE_SIGNING.md](CODE_SIGNING.md). Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org) (application in progress). Privacy: [PRIVACY.md](PRIVACY.md); dsurf has no telemetry.
