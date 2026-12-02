# dsurf

A Chromium-based, low-RAM browser with a Zen-style UI, built-in Shields (ad and tracker blocking), and an AI agent that keeps you in the loop. Written in Rust.

**Status: Phase 0 (groundwork).** Nothing browses yet. See [PLAN.md](PLAN.md) for the roadmap and [reports/](reports/) for the research behind it.

## Layout

| Crate | Purpose |
|---|---|
| `dsurf-branding` | Product identity constants. Some are load-bearing (keychain name, app id). |
| `dsurf-engine` | `Engine` trait: the only boundary to Chromium, plus the conformance suite every backend must pass. |
| `dsurf-engine-mock` | Deterministic in-memory backend for tests and UI work. |
| `dsurf-app` | The `dsurf` binary. |

The CEF backend (`dsurf-engine-cef`, `cef = "=158.0.0"`) arrives in Phase 1.

## Build

```sh
cargo test --workspace
cargo run -p dsurf-app -- demo   # scripted session on the mock engine, prints events as JSON
```

On WSL, keep the build directory on the Linux filesystem for speed:

```sh
CARGO_TARGET_DIR=~/.cache/dsurf-target cargo test --workspace
```

## License

[MPL-2.0](LICENSE). dsurf does not include GPL or AGPL code; ideas from other browsers are reimplemented clean-room.
