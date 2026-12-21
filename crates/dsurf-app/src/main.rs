//! dsurf entry point.
//!
//! Runs a short scripted session against the mock engine and prints the
//! event stream as JSON lines (a demo and smoke test of the engine API).

#![forbid(unsafe_code)]

use std::process::ExitCode;

use dsurf_branding::{PRODUCT_NAME, PRODUCT_TAGLINE};
use dsurf_engine::{Engine, Lifecycle, ProfileSpec, TabOptions};
use dsurf_engine_mock::MockEngine;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None | Some("demo") => run_demo(),
        Some("--version" | "-V") => {
            println!("{PRODUCT_NAME} {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Some("--help" | "-h") => {
            print_help();
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("{PRODUCT_NAME}: unknown argument {other:?}\n");
            print_help();
            ExitCode::from(2)
        }
    }
}

fn print_help() {
    println!("{PRODUCT_NAME}: {PRODUCT_TAGLINE}\n");
    println!("USAGE:\n    dsurf-demo [demo]  run a scripted session on the mock engine");
    println!("    dsurf-demo --version");
}

fn run_demo() -> ExitCode {
    let mut engine = MockEngine::new();
    engine.set_event_sink(Box::new(|event| match serde_json::to_string(&event) {
        Ok(line) => println!("{line}"),
        Err(e) => eprintln!("event serialization failed: {e}"),
    }));

    let result = (|| -> dsurf_engine::Result<()> {
        let caps = engine.capabilities();
        eprintln!("{PRODUCT_NAME}: engine backend = {}", caps.backend);

        let user = engine.load_profile(&ProfileSpec::user_default())?;
        let window = engine.open_window(user)?;
        let tab = engine.open_tab(window, "about:blank", TabOptions::default())?;
        engine.navigate(tab, "https://example.com/")?;
        engine.set_lifecycle(tab, Lifecycle::Discarded)?;
        engine.set_lifecycle(tab, Lifecycle::Active)?;
        engine.devtools_call(tab, "Browser.getVersion", serde_json::json!({}))?;

        let agent = engine.load_profile(&ProfileSpec::agent())?;
        let agent_window = engine.open_window(agent)?;
        engine.open_tab(
            agent_window,
            "https://example.org/",
            TabOptions {
                background: true,
                lite_mode: true,
                overlay: false,
                profile: None,
                ui: false,
                popup: None,
            },
        )?;

        engine.close_window(agent_window)?;
        engine.unload_profile(agent)?;
        engine.close_window(window)?;
        Ok(())
    })();

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{PRODUCT_NAME}: {e}");
            ExitCode::FAILURE
        }
    }
}
