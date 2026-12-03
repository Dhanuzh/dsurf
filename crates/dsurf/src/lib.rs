//! dsurf browser process entry.
//!
//! Every Chromium process (browser, renderer, GPU, utility) starts here.
//! Sub-processes return from [`run`] right after `execute_process`; the
//! browser process initialises CEF and runs one of two modes:
//!
//! - default: open a dsurf window (`--url=<url>` to pick the first page);
//! - `--selftest`: run the engine conformance suite inside real Chromium,
//!   print the result and exit (0 = pass).
//!
//! On Windows the entry is [`RunWinMain`], called by CEF's `bootstrap.exe`
//! (shipped as `dsurf.exe`), which sets up the sandbox before loading this
//! DLL. On Linux the `dsurf` binary calls [`run`] directly.

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

mod acp;
mod agent_host;
mod browser;
mod control;
mod default_browser;
mod launcher;
mod prefs;
mod share;
mod vault;

use cef::*;
use dsurf_engine::{Engine, ProfileSpec, TabOptions};
use dsurf_engine_cef::{CefEngine, CefEngineConfig, TabStyle};

const DEFAULT_URL: &str = "https://duckduckgo.com/";

/// Window -> (tabs in display order, active tab).
type Layout = std::collections::BTreeMap<
    dsurf_engine::WindowId,
    (Vec<dsurf_engine::TabId>, Option<dsurf_engine::TabId>),
>;

thread_local! {
    /// The interactive-mode engine lives on the UI thread for the whole run.
    static ENGINE: RefCell<Option<CefEngine>> = const { RefCell::new(None) };
    /// RAM governor (interactive mode).
    static GOVERNOR: RefCell<dsurf_tabs::Governor> = RefCell::new(dsurf_tabs::Governor::default());
    /// Engine events waiting for the governor. The sink only queues: it can
    /// fire while the governor is applying actions, so it must not borrow it.
    static PENDING_EVENTS: RefCell<Vec<dsurf_engine::EngineEvent>> = const { RefCell::new(Vec::new()) };
    /// Window -> (tabs in order, active tab), tracked from engine events for
    /// session saving.
    static LAYOUT: RefCell<Layout> = const { RefCell::new(std::collections::BTreeMap::new()) };
    static SESSION_PATH: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    static SAVE_SCHEDULED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Outstanding page probes: DevTools call -> tab.
    static PROBES: RefCell<std::collections::HashMap<dsurf_engine::CallId, dsurf_engine::TabId>> =
        RefCell::new(std::collections::HashMap::new());
}

/// Log to stderr and, if `DSURF_LOG_FILE` is set, append to that file
/// (Windows release builds have no console).
fn log(msg: &str) {
    eprintln!("{msg}");
    if let Some(path) = std::env::var_os("DSURF_LOG_FILE") {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = writeln!(f, "{msg}");
        }
    }
}

/// Debounce for session saves.
const SESSION_SAVE_DELAY_MS: i64 = 2_000;

fn track_layout(event: &dsurf_engine::EngineEvent) -> bool {
    use dsurf_engine::{EngineEvent as E, Lifecycle};
    LAYOUT.with(|l| {
        let mut l = l.borrow_mut();
        match event {
            E::TabOpened { tab, window } => {
                let entry = l.entry(*window).or_default();
                entry.0.push(*tab);
                entry.1.get_or_insert(*tab);
                true
            }
            E::LifecycleChanged {
                tab,
                lifecycle: Lifecycle::Active,
            } => {
                for (tabs, active) in l.values_mut() {
                    if tabs.contains(tab) {
                        *active = Some(*tab);
                    }
                }
                true
            }
            E::TabClosed { tab } => {
                for (tabs, active) in l.values_mut() {
                    tabs.retain(|t| t != tab);
                    if *active == Some(*tab) {
                        *active = tabs.first().copied();
                    }
                }
                true
            }
            E::WindowClosed { window } => {
                l.remove(window);
                false // never save the shrinking layout during shutdown
            }
            E::NavigationCommitted { .. } | E::TitleChanged { .. } => true,
            _ => false,
        }
    })
}

fn save_session() {
    SAVE_SCHEDULED.with(|f| f.set(false));
    browser::save_history();
    let Some(path) = SESSION_PATH.with(|p| p.borrow().clone()) else {
        return;
    };
    let session = if let Some(models) = browser::models() {
        let refs: Vec<_> = models.iter().collect();
        ENGINE.with(|e| {
            e.borrow()
                .as_ref()
                .map(|engine| dsurf_tabs::session::Session::capture_models(engine, &refs))
        })
    } else {
        let layout: Vec<_> = LAYOUT.with(|l| l.borrow().values().cloned().collect());
        if layout.iter().all(|(tabs, _)| tabs.is_empty()) {
            return;
        }
        ENGINE.with(|e| {
            e.borrow()
                .as_ref()
                .map(|engine| dsurf_tabs::session::Session::capture(engine, &layout))
        })
    };
    match session {
        Some(session) if session.tab_count() > 0 => match session.save(&path) {
            Ok(()) => log(&format!(
                "dsurf: session saved ({} tabs)",
                session.tab_count()
            )),
            Err(e) => log(&format!("dsurf: session save failed: {e}")),
        },
        _ => log("dsurf: session not saved (nothing to save)"),
    }
}

wrap_task! {
    struct SaveSessionTask;

    impl Task {
        fn execute(&self) {
            save_session();
        }
    }
}

fn schedule_session_save() {
    if SAVE_SCHEDULED.with(|f| f.replace(true)) {
        return;
    }
    let mut task = SaveSessionTask::new();
    post_delayed_task(ThreadId::UI, Some(&mut task), SESSION_SAVE_DELAY_MS);
}

/// How often the governor runs.
const GOVERNOR_INTERVAL_MS: i64 = 30_000;

/// Chromium features dsurf turns off. Unknown names are ignored by Chromium,
/// so stale entries are harmless; verify against `chrome://version` when
/// upgrading CEF.
const DISABLED_FEATURES: &[&str] = &[
    // On-device AI model (Gemini Nano, ~4 GB silent download) and the
    // Optimization Guide model/hints machinery around it.
    "OptimizationGuideModelDownloading",
    "OptimizationGuideOnDeviceModel",
    "OptimizationHintsFetching",
    "OptimizationTargetPrediction",
    "AIPromptAPI",
    "AISummarizationAPI",
    "AIWriterAPI",
    "AIRewriterAPI",
];

/// Total physical memory below which the spare renderer is disabled.
const LOW_RAM_BYTES: u64 = 8 * 1024 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Interactive,
    Selftest,
    /// `--probe-url`: load one page with Shields, evaluate `--probe-js`,
    /// print the result, exit (developer check, e.g. YouTube ads).
    Probe,
}

/// Select the CEF API version. Must be the first CEF call in the process,
/// before even parsing the command line.
pub fn init_cef_api() {
    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);
}

/// Run a dsurf process. Returns the process exit code.
/// Call [`init_cef_api`] first.
pub fn run(main_args: &MainArgs, cmd_line: &CommandLine, sandbox_info: *mut u8) -> i32 {
    let code = execute_process(Some(main_args), None, sandbox_info);
    if code >= 0 {
        return code; // renderer / GPU / utility process finished
    }

    let has = |name: &str| cmd_line.has_switch(Some(&CefString::from(name))) != 0;
    let value = |name: &str| {
        CefString::from(&cmd_line.switch_value(Some(&CefString::from(name)))).to_string()
    };
    // Test double for dcode-ai's ACP server (selftest only).
    if has("acp-fake") {
        return acp::fake_agent();
    }
    let mode = if has("selftest") {
        Mode::Selftest
    } else if has("probe-url") {
        Mode::Probe
    } else {
        Mode::Interactive
    };
    // Empty = restore the last session (or DEFAULT_URL if there is none).
    // A bare web address argument is what the OS passes when dsurf is the
    // default browser.
    let url = {
        let v = value("url");
        if v.is_empty() {
            url_args(cmd_line).into_iter().next().unwrap_or_default()
        } else {
            v
        }
    };

    let custom_dir = value("user-data-dir");
    let root_cache_path = match mode {
        Mode::Interactive | Mode::Probe if !custom_dir.is_empty() => PathBuf::from(custom_dir),
        Mode::Interactive | Mode::Probe => user_data_dir(),
        Mode::Selftest => {
            std::env::temp_dir().join(format!("dsurf-selftest-{}", std::process::id()))
        }
    };
    if let Err(e) = std::fs::create_dir_all(&root_cache_path) {
        eprintln!("dsurf: cannot create {}: {e}", root_cache_path.display());
        return 1;
    }

    let settings = Settings {
        no_sandbox: i32::from(sandbox_info.is_null()),
        root_cache_path: CefString::from(root_cache_path.to_string_lossy().as_ref()),
        // Load-bearing names, see dsurf-branding.
        keychain_service_name: CefString::from(dsurf_branding::SAFE_STORAGE_NAME),
        keychain_account_name: CefString::from(dsurf_branding::SAFE_STORAGE_ACCOUNT),
        // Never expose a DevTools port; the agent uses the in-process channel.
        remote_debugging_port: 0,
        ..Default::default()
    };

    let ready = Arc::new(AtomicBool::new(false));
    // `--shields=off` disables blocking (benchmarks, debugging breakage).
    let shields_on = value("shields") != "off";
    // `--chrome-ui`: Chrome-style window with Chrome's toolbar, one tab
    // (the pre-Phase 3 shell, kept for comparison and extension testing).
    let chrome_ui = has("chrome-ui");
    let mut app = DsurfApp::new(
        ready.clone(),
        mode,
        url,
        root_cache_path.clone(),
        shields_on,
        chrome_ui,
    );
    if initialize(
        Some(main_args),
        Some(&settings),
        Some(&mut app),
        sandbox_info,
    ) != 1
    {
        eprintln!("dsurf: CEF initialize failed");
        return 1;
    }

    let code = match mode {
        Mode::Interactive => {
            let running = write_running_file();
            let exec = value("exec-agent");
            if !exec.is_empty() {
                exec_agent(exec, value("exec-args"), has("exec-trusted"));
            }
            run_message_loop();
            if let Some(p) = running {
                let _ = std::fs::remove_file(p);
            }
            // Settings › Privacy: forget history when dsurf closes.
            if prefs::with(|p| p.clear_history_on_exit) {
                let mut dirs = vec![root_cache_path.join("Default")];
                dirs.extend(prefs::with(|p| {
                    p.profiles
                        .iter()
                        .map(|x| root_cache_path.join(prefs::profile_dir(&x.id)))
                        .collect::<Vec<_>>()
                }));
                for d in dirs {
                    let _ = std::fs::remove_file(d.join("dsurf-history.json"));
                }
            }
            let code = EXEC_CODE.load(Ordering::SeqCst);
            if code >= 0 {
                ENGINE.with(|e| e.borrow_mut().take());
                shutdown();
                return code;
            }
            ENGINE.with(|e| e.borrow_mut().take());
            0
        }
        Mode::Selftest => selftest(&ready, root_cache_path.clone(), !sandbox_info.is_null()),
        Mode::Probe => probe(
            &ready,
            root_cache_path.clone(),
            !sandbox_info.is_null(),
            &value("probe-url"),
            &value("probe-js"),
            value("probe-wait").parse().unwrap_or(15),
            value("shields") != "off",
        ),
    };
    shutdown();
    if mode == Mode::Selftest {
        let _ = std::fs::remove_dir_all(&root_cache_path);
    }
    code
}

/// Developer probe: load `url` (Shields as configured, incl. converted uBO
/// scriptlets from the profile's cache), wait, print `js`'s value.
fn probe(
    ready: &AtomicBool,
    root: PathBuf,
    sandboxed: bool,
    url: &str,
    js: &str,
    wait_s: u64,
    shields_on: bool,
) -> i32 {
    let start = std::time::Instant::now();
    while !ready.load(Ordering::SeqCst) {
        do_message_loop_work();
        std::thread::sleep(std::time::Duration::from_millis(5));
        if start.elapsed().as_secs() > 30 {
            return 1;
        }
    }
    let filter: Option<Arc<dyn dsurf_engine::RequestFilter>> = if shields_on {
        let sh = Arc::new(dsurf_shields::Shields::empty());
        let dir = root.join("Shields");
        let sources: Vec<_> = dsurf_shields::lists::default_lists().collect();
        let n = dsurf_shields::updater::load_cached(&sh, &dir, &sources);
        println!(
            "probe: {n} cached lists; scriptlets for page: {} bytes",
            sh.page_script_for(url).map_or(0, |s| s.len())
        );
        Some(sh)
    } else {
        None
    };
    let mut engine = CefEngine::new(CefEngineConfig {
        root_cache_path: root,
        chrome_toolbar: false,
        quit_when_last_window_closes: false,
        sandbox_enabled: sandboxed,
        serve_test_hosts: false,
        style: TabStyle::Alloy,
        request_filter: filter,
        ui: None,
        accelerators: None,
        download_dir: None,
        page_hook: None,
    });
    let result = (|| -> Result<serde_json::Value, String> {
        let profile = engine
            .load_profile(&ProfileSpec {
                name: "probe".into(),
                purpose: dsurf_engine::ProfilePurpose::User,
                storage: dsurf_engine::ProfileStorage::Ephemeral,
            })
            .map_err(|e| e.to_string())?;
        let window = engine.open_window(profile).map_err(|e| e.to_string())?;
        let tab = engine
            .open_tab(window, url, TabOptions::default())
            .map_err(|e| e.to_string())?;
        let until = std::time::Instant::now() + std::time::Duration::from_secs(wait_s);
        while std::time::Instant::now() < until {
            do_message_loop_work();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let call = engine
            .devtools_call(
                tab,
                "Runtime.evaluate",
                serde_json::json!({"expression": js, "returnByValue": true, "awaitPromise": true}),
            )
            .map_err(|e| e.to_string())?;
        wait_devtools_result(&mut engine, call)
    })();
    match &result {
        Ok(v) => println!("probe result: {}", v["result"]["value"]),
        Err(e) => println!("probe error: {e}"),
    }
    for _ in 0..100 {
        do_message_loop_work();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    drop(engine);
    i32::from(result.is_err())
}

/// Exit code of the `--exec-agent` program (-1: none ran).
/// The interactive profile root (`User Data`), for Settings › About.
static PROFILE_ROOT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

pub(crate) fn profile_root() -> Option<&'static PathBuf> {
    PROFILE_ROOT.get()
}

/// Settings › Tabs: put hidden tabs to sleep after `minutes` (0 = never).
pub(crate) fn set_sleep_after(minutes: u32) {
    let after = if minutes == 0 {
        // Effectively never (memory pressure still discards).
        std::time::Duration::from_secs(10 * 365 * 24 * 3600)
    } else {
        std::time::Duration::from_secs(u64::from(minutes) * 60)
    };
    GOVERNOR.with(|g| {
        let mut g = g.borrow_mut();
        g.policy.sleep_after = after;
        g.policy.freeze_after = g.policy.freeze_after.min(after);
    });
}

/// Profiles removed in Settings: delete their folders on the next start
/// (CEF may hold files open while running).
fn remove_orphan_profiles(root: &std::path::Path) {
    let keep: Vec<String> = prefs::with(|p| {
        p.profiles
            .iter()
            .map(|x| prefs::profile_dir(&x.id))
            .collect()
    });
    let Ok(dir) = std::fs::read_dir(root) else {
        return;
    };
    for e in dir.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with("Profile-") && !keep.contains(&name) && e.path().is_dir() {
            match std::fs::remove_dir_all(e.path()) {
                Ok(()) => log(&format!("dsurf: removed deleted profile {name}")),
                Err(err) => log(&format!("dsurf: cannot remove {name}: {err}")),
            }
        }
    }
}

static EXEC_CODE: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);

/// Developer/integration check: once the browser is up, run `program`
/// (args separated by `|`) with a one-time `DSURF_TOKEN`, so it can use the
/// control socket without the doorbell; quit with its exit code.
///
/// `--exec-trusted`: launch it the way the agent panel launches dcode-ai
/// (panel token, follows the user's tab).
fn exec_agent(program: String, args: String, trusted: bool) {
    let token = if trusted {
        control::issue_panel_token()
    } else {
        control::issue_token()
    };
    let _ = std::thread::Builder::new()
        .name("dsurf-exec-agent".into())
        .spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(4));
            let args: Vec<&str> = args.split('|').filter(|a| !a.is_empty()).collect();
            let status = std::process::Command::new(&program)
                .args(&args)
                .env("DSURF_TOKEN", &token)
                .env("DSURF_FOLLOW_USER", if trusted { "1" } else { "0" })
                // WSL: pass them through to Linux programs.
                .env("WSLENV", "DSURF_TOKEN/u:DSURF_FOLLOW_USER/u")
                .status();
            let code = status.ok().and_then(|s| s.code()).unwrap_or(1);
            log(&format!("dsurf: --exec-agent finished with {code}"));
            EXEC_CODE.store(code, Ordering::SeqCst);
            agent_host::post(agent_host::Op::Quit);
        });
}

/// `<config>/dsurf/running.json`: tells local coding agents (dcode-ai) that
/// dsurf is running and where its `dsurf-mcp` relay is. Holds no secret;
/// connecting still goes through the owner-only socket and the doorbell.
fn write_running_file() -> Option<PathBuf> {
    let dir = user_data_dir().parent()?.to_path_buf();
    let exe = std::env::current_exe().ok()?;
    let relay = exe.with_file_name(if cfg!(windows) {
        "dsurf-mcp.exe"
    } else {
        "dsurf-mcp"
    });
    let path = dir.join("running.json");
    let body = serde_json::json!({
        "pid": std::process::id(),
        "relay": relay,
        "version": env!("CARGO_PKG_VERSION"),
    });
    std::fs::create_dir_all(&dir).ok()?;
    std::fs::write(&path, body.to_string()).ok()?;
    Some(path)
}

/// The user's Downloads folder.
pub(crate) fn downloads_dir() -> PathBuf {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    if !cfg!(windows)
        && let Some(x) = std::env::var_os("XDG_DOWNLOAD_DIR")
    {
        return PathBuf::from(x);
    }
    home.join("Downloads")
}

fn user_data_dir() -> PathBuf {
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
    };
    base.unwrap_or_else(std::env::temp_dir)
        .join(dsurf_branding::PROFILE_DIR_NAME)
        .join("User Data")
}

fn selftest(ready: &AtomicBool, root_cache_path: PathBuf, sandboxed: bool) -> i32 {
    let start = std::time::Instant::now();
    while !ready.load(Ordering::SeqCst) {
        do_message_loop_work();
        std::thread::sleep(std::time::Duration::from_millis(5));
        if start.elapsed().as_secs() > 30 {
            eprintln!("dsurf selftest: CEF context never initialised");
            return 1;
        }
    }
    let recorder = Arc::new(RecordingFilter {
        inner: dsurf_shields::Shields::from_lists(&["||ads.test^\na.test##.ad-banner".to_owned()]),
        log: std::sync::Mutex::new(Vec::new()),
    });
    let mut engine = CefEngine::new(CefEngineConfig {
        root_cache_path,
        chrome_toolbar: false,
        quit_when_last_window_closes: false,
        sandbox_enabled: sandboxed,
        serve_test_hosts: true,
        style: TabStyle::Alloy,
        request_filter: Some(recorder.clone()),
        ui: None,
        accelerators: None,
        download_dir: None,
        page_hook: None,
    });
    let caps = engine.capabilities();
    println!(
        "dsurf selftest: backend={} sandbox={:?}",
        caps.backend, caps.renderer_sandbox
    );

    let root_for_ui = root_cache_path_ui(&engine);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        dsurf_engine::conformance::run_all(&mut engine, &mut || do_message_loop_work());
        shields_check(&mut engine, &recorder);
    }));
    // Let closing browsers finish before shutdown.
    for _ in 0..200 {
        do_message_loop_work();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    drop(engine);
    let result = result.and_then(|()| {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            ui_check(root_for_ui, sandboxed);
        }))
    });
    for _ in 0..200 {
        do_message_loop_work();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    ENGINE.with(|e| e.borrow_mut().take());
    let (code, line) = match result {
        Ok(()) => (
            0,
            format!(
                "dsurf selftest: PASS backend={} sandbox={:?} ({} ms)",
                caps.backend,
                caps.renderer_sandbox,
                start.elapsed().as_millis()
            ),
        ),
        Err(panic) => {
            let why = panic
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                .unwrap_or_default();
            (1, format!("dsurf selftest: FAIL {why}"))
        }
    };
    println!("{line}");
    // Windows release builds have no console (bootstrap.exe is a GUI app).
    if let Some(path) = std::env::var_os("DSURF_SELFTEST_LOG") {
        let _ = std::fs::write(path, format!("{line}\n"));
    }
    code
}

fn root_cache_path_ui(_engine: &CefEngine) -> PathBuf {
    std::env::temp_dir().join(format!("dsurf-selftest-{}", std::process::id()))
}

/// Pump the message loop until `cond` holds (selftest only). `cond` may
/// borrow ENGINE; nothing is borrowed while CEF runs.
fn pump_until(what: &str, secs: u64, mut cond: impl FnMut() -> bool) {
    let start = std::time::Instant::now();
    while !cond() {
        assert!(start.elapsed().as_secs() < secs, "timeout: {what}");
        do_message_loop_work();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

fn unsafe_set_env(key: &str, value: &std::path::Path) {
    #[allow(unsafe_code)]
    // SAFETY: selftest only; no other Rust thread reads the environment.
    unsafe {
        std::env::set_var(key, value);
    }
}

fn unsafe_remove_env(key: &str) {
    #[allow(unsafe_code)]
    // SAFETY: selftest only; no other Rust thread reads the environment.
    unsafe {
        std::env::remove_var(key);
    }
}

fn with_engine<R>(f: impl FnOnce(&mut CefEngine) -> R) -> R {
    ENGINE.with(|e| f(e.borrow_mut().as_mut().expect("engine")))
}

/// Zen UI end to end in Chromium: the sidebar page loads and talks to the
/// browser, tabs/split/popups/reopen/workspaces work through UI commands,
/// and the session keeps the layout.
fn ui_check(root_cache_path: PathBuf, sandboxed: bool) {
    let import_home = root_cache_path.join("import-home");
    use dsurf_engine::Lifecycle;
    prefs::init(root_cache_path.join("prefs.json"));
    let ui_shields = Arc::new(dsurf_shields::Shields::empty());
    let mut engine = CefEngine::new(CefEngineConfig {
        root_cache_path,
        chrome_toolbar: false,
        quit_when_last_window_closes: false,
        sandbox_enabled: sandboxed,
        serve_test_hosts: true,
        style: TabStyle::Alloy,
        request_filter: Some(Arc::clone(&ui_shields) as Arc<dyn dsurf_engine::RequestFilter>),
        ui: Some(dsurf_engine_cef::UiConfig {
            files: Arc::new(browser::ui_file),
            on_command: Arc::new(browser::on_command),
            width: browser::SIDEBAR_WIDTH,
        }),
        accelerators: Some(Arc::new(browser::accelerator)),
        download_dir: Some(std::env::temp_dir().join(format!("dsurf-dl-{}", std::process::id()))),
        page_hook: Some(Arc::new(prefs::page_hook)),
    });
    engine.set_event_sink(Box::new(|event| browser::on_event(&event)));
    let profile = engine
        .load_profile(&ProfileSpec {
            name: "ui-check".into(),
            purpose: dsurf_engine::ProfilePurpose::User,
            storage: dsurf_engine::ProfileStorage::Ephemeral,
        })
        .expect("profile");
    let agent_json = std::env::temp_dir().join(format!("dsurf-agent-{}.json", std::process::id()));
    let mut state = browser::Browser::new(
        profile,
        Some(Arc::clone(&ui_shields)),
        std::env::temp_dir().join(format!("dsurf-unused-{}.json", std::process::id())),
        agent_json.clone(),
    );
    state.set_zap_path(std::env::temp_dir().join(format!("dsurf-zap-{}.json", std::process::id())));
    let window = state
        .new_window(&mut engine, "https://a.test/")
        .expect("window");
    ENGINE.with(|e| *e.borrow_mut() = Some(engine));
    browser::install(state);

    let model = || browser::models().expect("models").remove(0);
    let url_of = |t: dsurf_engine::TabId| {
        with_engine(|e| {
            e.tab_state(t)
                .map(|s| s.current().url.clone())
                .unwrap_or_default()
        })
    };
    let life = |t: dsurf_engine::TabId| with_engine(|e| e.tab_state(t).expect("tab").lifecycle);
    let cmd = |v: serde_json::Value| browser::on_command(window, v.to_string());

    // 1. The sidebar page loaded, ran its script and reached the browser
    //    through the dsurf.ui command endpoint.
    pump_until("sidebar ready", 15, || browser::ui_ready_count(window) > 0);
    let first = model().active().expect("active");
    pump_until("a.test loads", 10, || url_of(first) == "https://a.test/");

    // 2. Address field: new tab from typed host.
    cmd(serde_json::json!({"cmd": "navigate", "text": "b.test", "new_tab": true}));
    pump_until("second tab", 10, || model().all_tabs().len() == 2);
    let second = model().active().expect("active");
    assert_ne!(first, second);
    pump_until("b.test loads", 10, || url_of(second) == "https://b.test/");
    assert_eq!(life(first), Lifecycle::Hidden, "inactive tab is hidden");

    // 3. Split view shows both.
    cmd(serde_json::json!({"cmd": "split", "tabs": [first.0, second.0]}));
    pump_until("split", 10, || {
        life(first) == Lifecycle::Active && life(second) == Lifecycle::Active
    });

    // 4. target=_blank becomes a dsurf tab (clicked with trusted input).
    let snap = with_engine(|e| {
        let call = e
            .devtools_call(first, "Accessibility.getFullAXTree", serde_json::json!({}))
            .expect("ax");
        dsurf_agent::snapshot::snapshot(&wait_devtools(e, call))
    });
    with_engine(|e| {
        let mut cdp = |method: &str, params: serde_json::Value| {
            let call = e
                .devtools_call(first, method, params)
                .map_err(|x| x.to_string())?;
            wait_devtools_result(e, call)
        };
        dsurf_agent::actions::perform(
            &mut cdp,
            &dsurf_agent::actions::Action::Click {
                backend: ref_of(&snap, "link \"pop\""),
            },
        )
        .expect("click pop");
    });
    pump_until("popup tab", 10, || model().all_tabs().len() == 3);
    let popup = model().active().expect("active");
    pump_until("popup loads", 10, || {
        url_of(popup) == "https://c.test/popup"
    });
    assert!(
        model().split.is_empty(),
        "activating a tab outside the split leaves split view"
    );

    // 5. Close + reopen keeps history.
    cmd(serde_json::json!({"cmd": "close_tab", "tab": popup.0}));
    pump_until("closed", 10, || model().all_tabs().len() == 2);
    cmd(serde_json::json!({"cmd": "reopen_closed_tab"}));
    pump_until("reopened", 10, || model().all_tabs().len() == 3);
    let reopened = model().active().expect("active");
    pump_until("reopened url", 10, || {
        url_of(reopened) == "https://c.test/popup"
    });

    // 6. Workspaces: a new one is empty; switching back restores its tab.
    cmd(serde_json::json!({"cmd": "new_workspace", "text": "Work", "icon": "W"}));
    pump_until("workspace", 10, || model().workspaces.len() == 2);
    assert!(model().visible().is_empty());
    pump_until("all hidden", 10, || {
        life(first) != Lifecycle::Active && life(reopened) != Lifecycle::Active
    });
    cmd(serde_json::json!({"cmd": "prev_workspace"}));
    pump_until("back to Home", 10, || {
        model().current == 0 && life(reopened) == Lifecycle::Active
    });

    // 7. Keyboard shortcut path (accelerator table → command).
    assert_eq!(
        browser::accelerator(dsurf_engine_cef::KeyPress {
            key_code: 0x53,
            ctrl: true,
            shift: true,
            alt: false,
            meta: false
        })
        .as_deref(),
        Some("toggle_split")
    );
    cmd(serde_json::json!({"cmd": "toggle_split"}));
    pump_until("toggle split", 10, || model().split.len() == 2);

    // 8. Agent end to end (scripted model, real browser plumbing): types via
    //    trusted input, then an injected-style navigation to another site
    //    needs approval; the user denies and the page never changes.
    cmd(serde_json::json!({"cmd": "unsplit"}));
    cmd(serde_json::json!({"cmd": "activate", "tab": first.0}));
    pump_until("first active", 10, || {
        model().active() == Some(first) && life(first) == Lifecycle::Active
    });
    let script =
        std::env::temp_dir().join(format!("dsurf-agent-script-{}.json", std::process::id()));
    let tool = |name: &str, input: serde_json::Value| {
        serde_json::json!({"model": "scripted", "stop_reason": "tool_use", "usage": {},
            "content": [{"type": "tool_use", "id": format!("t-{name}"), "name": name, "input": input}]})
    };
    std::fs::write(
        &script,
        serde_json::to_vec(&vec![
            tool(
                "type",
                serde_json::json!({"ref": "e3", "text": "hello agent", "submit": false}),
            ),
            tool(
                "navigate",
                serde_json::json!({"url": "https://evil.test/?leak=1"}),
            ),
            tool("finish", serde_json::json!({"answer": "done"})),
        ])
        .expect("json"),
    )
    .expect("script");
    unsafe_set_env("DSURF_AGENT_SCRIPT", &script);
    cmd(serde_json::json!({"cmd": "agent_run", "text": "type hello agent", "mode": "act"}));
    pump_until("approval requested", 20, || {
        browser::awaiting_approval(window)
    });
    assert!(
        with_engine(|e| e.dock_visible(window)),
        "agent panel docks on the right"
    );
    cmd(serde_json::json!({"cmd": "agent_approve", "allow": false}));
    pump_until("agent finished", 20, || !browser::agent_running(window));
    let typed = with_engine(|e| {
        let call = e
            .devtools_call(
                first,
                "Runtime.evaluate",
                serde_json::json!({"expression": "document.getElementById('q').value", "returnByValue": true}),
            )
            .expect("eval");
        wait_devtools(e, call)
    });
    assert_eq!(
        typed["result"]["value"], "hello agent",
        "agent typed: {typed}"
    );
    assert_eq!(
        url_of(first),
        "https://a.test/",
        "denied navigation never happened"
    );
    let _ = std::fs::remove_file(&script);

    // 9. MCP over the real control socket: doorbell, isolated agent window,
    //    snapshot + trusted click.
    let control_name = if cfg!(windows) {
        format!("dsurf-selftest-{}", std::process::id())
    } else {
        std::env::temp_dir()
            .join(format!("dsurf-selftest-{}", std::process::id()))
            .join("control.sock")
            .to_string_lossy()
            .into_owned()
    };
    unsafe_set_env("DSURF_CONTROL_NAME", std::path::Path::new(&control_name));
    control::start();
    std::thread::sleep(std::time::Duration::from_millis(200));
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let r = (|| -> Result<String, String> {
            let mut c = dsurf_mcp::Client::connect("selftest-client")?;
            let opened = c.call("tabs.open", serde_json::json!({"url": "https://b.test/"}))?;
            let tab = opened["tab"].as_u64().ok_or("no tab")?;
            // Wait for the page, then snapshot and click "next".
            let mut snap = String::new();
            for _ in 0..100 {
                snap = c
                    .call("page.snapshot", serde_json::json!({"tab": tab}))?
                    .as_str()
                    .unwrap_or("")
                    .to_owned();
                if snap.contains("link \"next\"") {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            let r = snap
                .lines()
                .find(|l| l.contains("link \"next\""))
                .and_then(|l| l.split("[ref=").nth(1))
                .and_then(|x| x.split(']').next())
                .ok_or_else(|| format!("no next link in {snap}"))?
                .to_owned();
            c.call("page.click", serde_json::json!({"tab": tab, "ref": r}))?;
            let mut navigated = false;
            for _ in 0..100 {
                let tabs = c.call("tabs.list", serde_json::json!({}))?;
                if tabs.to_string().contains("https://d.test/") {
                    navigated = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            if !navigated {
                return Err("click did not navigate".into());
            }
            // Raw CDP stream (what dcode-ai's browser tool uses).
            let send = |c: &mut dsurf_mcp::Client, m: &str, p: serde_json::Value| {
                c.call(
                    "cdp.send",
                    serde_json::json!({"tab": tab, "method": m, "params": p}),
                )
            };
            if send(&mut c, "Runtime.enable", serde_json::json!({})).is_ok() {
                return Err("cdp.send worked before cdp.attach".into());
            }
            c.call("cdp.attach", serde_json::json!({"tab": tab}))?;
            send(&mut c, "Runtime.enable", serde_json::json!({}))?;
            let two = send(
                &mut c,
                "Runtime.evaluate",
                serde_json::json!({"expression": "console.log('cdp-ok'); 1+1", "returnByValue": true}),
            )?;
            if two["result"]["value"] != 2 {
                return Err(format!("evaluate gave {two}"));
            }
            if send(&mut c, "Network.getAllCookies", serde_json::json!({})).is_ok()
                || send(&mut c, "Target.getTargets", serde_json::json!({})).is_ok()
            {
                return Err("cookie/target methods must be blocked".into());
            }
            for _ in 0..50 {
                if c.events.iter().any(|e| {
                    e["params"]["method"] == "Runtime.consoleAPICalled"
                        && e.to_string().contains("cdp-ok")
                }) {
                    return Ok(snap);
                }
                let _ = c.call("tabs.list", serde_json::json!({}))?;
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            Err("no console event over the CDP stream".into())
        })();
        let _ = tx.send(r);
    });
    pump_until("doorbell", 15, browser::doorbell_pending);
    let identity = browser::doorbell_identity().expect("identity");
    let exe = identity.split('\n').nth(1).unwrap_or("?");
    assert!(
        exe != "?" && (exe.contains('/') || exe.contains('\\')),
        "doorbell knows the client program: {identity:?}"
    );
    cmd(serde_json::json!({"cmd": "doorbell_answer", "allow": true}));
    let mut mcp_result = None;
    pump_until("mcp client", 30, || {
        if let Ok(r) = rx.try_recv() {
            mcp_result = Some(r);
        }
        mcp_result.is_some()
    });
    let snap = mcp_result.expect("result").expect("mcp flow");
    assert!(
        snap.starts_with("<untrusted_page_content"),
        "MCP snapshots are marked untrusted"
    );
    assert_eq!(
        browser::models().expect("models").len(),
        1,
        "agent window is not saved in the session"
    );

    // 9a. Password-blind vault fill: the scripted model only names the
    //     fields; the browser asks the user and types the saved secret.
    let vault_dir = std::env::temp_dir().join(format!("dsurf-vault-{}", std::process::id()));
    vault::init(&vault_dir);
    cmd(
        serde_json::json!({"cmd": "vault_save", "site": "a.test", "username": "user1", "text": "s3cret-pw"}),
    );
    pump_until("vault saved", 10, || {
        vault::username("a.test").as_deref() == Some("user1")
    });
    let vault_script =
        std::env::temp_dir().join(format!("dsurf-vault-script-{}.json", std::process::id()));
    std::fs::write(
        &vault_script,
        serde_json::to_vec(&vec![
            serde_json::json!({"model": "scripted", "stop_reason": "tool_use", "usage": {},
                "content": [{"type": "tool_use", "id": "t-fill", "name": "fill_login", "input": {"username_ref": "e3", "password_ref": "e3"}}]}),
            serde_json::json!({"model": "scripted", "stop_reason": "tool_use", "usage": {},
                "content": [{"type": "tool_use", "id": "t-done", "name": "finish", "input": {"answer": "logged in"}}]}),
        ])
        .expect("json"),
    )
    .expect("vault script");
    unsafe_set_env("DSURF_AGENT_SCRIPT", &vault_script);
    cmd(serde_json::json!({"cmd": "activate", "tab": first.0}));
    pump_until("first active for vault", 10, || {
        model().active() == Some(first) && life(first) == Lifecycle::Active
    });
    with_engine(|e| e.navigate(first, "https://a.test/")).expect("nav a");
    pump_until("a.test for vault", 10, || {
        url_of(first) == "https://a.test/"
    });
    cmd(serde_json::json!({"cmd": "agent_run", "text": "log in", "mode": "act"}));
    pump_until("vault approval", 20, browser::any_approval_pending);
    cmd(serde_json::json!({"cmd": "agent_approve", "allow": true}));
    pump_until("vault agent done", 20, || !browser::agent_running(window));
    let filled = with_engine(|e| {
        let call = e
            .devtools_call(first, "Runtime.evaluate", serde_json::json!({"expression": "document.getElementById('q').value", "returnByValue": true}))
            .expect("eval");
        wait_devtools(e, call)
    });
    assert_eq!(
        filled["result"]["value"], "s3cret-pw",
        "vault filled the field"
    );
    let _ = std::fs::remove_file(&vault_script);
    vault::forget("a.test"); // also removes the OS keychain entry
    let _ = std::fs::remove_dir_all(&vault_dir);

    // 9b. Background agent task: runs in the agent-profile window and
    //     reports to the Inbox of the window that started it.
    let bg_script =
        std::env::temp_dir().join(format!("dsurf-bg-script-{}.json", std::process::id()));
    std::fs::write(
        &bg_script,
        serde_json::to_vec(&vec![serde_json::json!({"model": "scripted", "stop_reason": "tool_use", "usage": {},
            "content": [{"type": "tool_use", "id": "t-finish", "name": "finish", "input": {"answer": "bg done"}}]})])
        .expect("json"),
    )
    .expect("bg script");
    unsafe_set_env("DSURF_AGENT_SCRIPT", &bg_script);
    cmd(
        serde_json::json!({"cmd": "agent_run", "text": "check the page", "mode": "act", "background": true}),
    );
    pump_until("background task done", 20, || {
        browser::task_status(1).as_deref() == Some("done")
    });
    assert_eq!(browser::task_answer(1).as_deref(), Some("bg done"));
    //     Work: the goal runs as a helper task and its finding lands on
    //     the canvas as the answer (offline: no planning/write-up model).
    cmd(serde_json::json!({"cmd": "work_start", "text": "find the answer"}));
    pump_until("work done", 25, || {
        browser::work_latest().is_some_and(|(s, _)| s == "done")
    });
    let (_, nodes) = browser::work_latest().expect("work");
    assert!(
        nodes.iter().any(|(k, s, _)| k == "helper" && s == "done"),
        "helper finished: {nodes:?}"
    );
    assert!(
        nodes
            .iter()
            .any(|(k, _, t)| k == "answer" && t.contains("bg done")),
        "answer on the canvas: {nodes:?}"
    );
    let _ = std::fs::remove_file(&bg_script);

    // 9c. The agent panel on dcode-ai over ACP (a fake ACP agent): dsurf
    //     launches it with a panel token, it connects back through the
    //     control socket without a doorbell, reads the user's tab, asks a
    //     tool approval (shown as a dsurf approval) and answers.
    unsafe_remove_env("DSURF_AGENT_SCRIPT");
    let exe = std::env::current_exe().expect("exe");
    std::fs::write(
        &agent_json,
        serde_json::json!({"backend": "dcode", "dcode_command": [exe, "--acp-fake"]}).to_string(),
    )
    .expect("agent.json");
    let user_title = with_engine(|e| e.tab_state(model().active().expect("active")))
        .expect("state")
        .current()
        .title
        .clone();
    cmd(
        serde_json::json!({"cmd": "agent_run", "text": "what is this page?", "mode": "ask", "background": true}),
    );
    let mut polls = 0u32;
    pump_until("dcode-ai asks approval", 30, || {
        let st = browser::task_status(3);
        polls += 1;
        if polls.is_multiple_of(200) && std::env::var_os("DSURF_TRACE").is_some() {
            log(&format!(
                "[dsurf-trace] task 3: {st:?} {:?}",
                browser::task_answer(3)
            ));
        }
        assert!(
            !matches!(st.as_deref(), Some("error" | "done")),
            "dcode-ai task ended early ({st:?}): {:?}",
            browser::task_answer(3)
        );
        browser::task_approval(3).is_some()
    });
    let why = browser::task_approval(3).expect("approval");
    assert!(why.contains("dcode-ai wants to"), "{why}");
    assert!(
        !browser::doorbell_pending(),
        "the panel's dcode-ai needs no doorbell"
    );
    cmd(serde_json::json!({"cmd": "task_approve", "task": 3, "allow": true}));
    pump_until("dcode-ai answered", 20, || {
        browser::task_status(3).as_deref() == Some("done")
    });
    let answer = browser::task_answer(3).unwrap_or_default();
    assert!(
        answer.contains("fake answer: allow") && answer.contains(&user_title),
        "answer {answer:?} names the user's tab {user_title:?}"
    );
    let _ = std::fs::remove_file(&agent_json);

    // 10. Zen features.
    let eval_gesture = |tab: dsurf_engine::TabId, js: &str| {
        with_engine(|e| {
            let call = e
                .devtools_call(
                    tab,
                    "Runtime.evaluate",
                    serde_json::json!({"expression": js, "userGesture": true}),
                )
                .expect("eval");
            wait_devtools(e, call)
        })
    };
    let active_tab = || model().active().expect("active");
    //  a. Floating URL bar opens over the page and closes.
    cmd(serde_json::json!({"cmd": "focus_address"}));
    pump_until("float bar shown", 15, || {
        with_engine(|e| e.float_visible(window))
    });
    pump_until("float page ready", 15, || {
        browser::float_ready_count(window) > 0
    });
    cmd(serde_json::json!({"cmd": "float_close"}));
    pump_until("float bar hidden", 10, || {
        with_engine(|e| !e.float_visible(window))
    });
    //  b. Glance: a `_dsurf_glance` popup opens a floating preview that is
    //     not a sidebar tab; "Open as tab" turns it into one.
    let before = model().all_tabs().len();
    let a = active_tab();
    eval_gesture(a, "window.open('https://c.test/glance', '_dsurf_glance')");
    pump_until("glance open", 10, || browser::glance_tab(window).is_some());
    let g = browser::glance_tab(window).expect("glance");
    pump_until("glance loads", 10, || url_of(g) == "https://c.test/glance");
    assert_eq!(
        model().all_tabs().len(),
        before,
        "glance is not a sidebar tab"
    );
    cmd(serde_json::json!({"cmd": "glance_close"}));
    pump_until("glance closed", 10, || {
        browser::glance_tab(window).is_none()
    });
    //     Alt+click through the early page hook opens Glance too.
    eval_gesture(
        a,
        "document.getElementById('next').dispatchEvent(new MouseEvent('click', {altKey: true, bubbles: true, cancelable: true}))",
    );
    pump_until("alt-click glance", 10, || {
        browser::glance_tab(window).is_some()
    });
    let g = browser::glance_tab(window).expect("glance");
    pump_until("alt glance loads", 10, || url_of(g) == "https://d.test/");
    assert_eq!(
        url_of(a),
        "https://a.test/",
        "Alt+click did not navigate the page"
    );
    cmd(serde_json::json!({"cmd": "glance_close"}));
    pump_until("glance closed again", 10, || {
        browser::glance_tab(window).is_none()
    });
    eval_gesture(a, "window.open('https://c.test/glance', '_dsurf_glance')");
    pump_until("glance reopened", 10, || {
        browser::glance_tab(window).is_some()
    });
    cmd(serde_json::json!({"cmd": "glance_expand"}));
    pump_until("glance → tab", 10, || {
        model().all_tabs().len() == before + 1 && browser::glance_tab(window).is_none()
    });
    let expanded = active_tab();
    pump_until("expanded url", 10, || {
        url_of(expanded) == "https://c.test/glance"
    });
    //  c. Zap: the picker's report hides the selector on that site.
    eval_gesture(
        expanded,
        "window.open('https://zap.dsurf.invalid/#' + encodeURIComponent('div.ad-banner'), '_dsurf_zap')",
    );
    pump_until("zapped", 10, || ui_shields.user_hide_count("c.test") == 1);
    //  d. Folders, rename, pinned reset.
    cmd(serde_json::json!({"cmd": "new_folder", "text": "Reading", "tab": expanded.0}));
    pump_until("folder", 10, || {
        model()
            .workspace()
            .folders
            .first()
            .is_some_and(|f| f.tabs == [expanded])
    });
    cmd(serde_json::json!({"cmd": "rename_tab", "tab": expanded.0, "text": "My glance"}));
    pump_until("renamed", 10, || {
        model()
            .names
            .get(&expanded)
            .is_some_and(|n| n == "My glance")
    });
    cmd(serde_json::json!({"cmd": "toggle_pin", "tab": first.0}));
    pump_until("pinned url", 10, || {
        model()
            .pinned_urls
            .get(&first)
            .is_some_and(|u| u == "https://a.test/")
    });
    //  e. Split orientation and sidebar side.
    cmd(serde_json::json!({"cmd": "split_layout_horizontal"}));
    pump_until("stacked split", 10, || {
        model().split_layout == dsurf_tabs::model::SplitLayout::Horizontal
            && model().split.len() == 2
    });
    //     Grid: 3+ tabs shown 2×2; views move between panels and stay alive.
    cmd(serde_json::json!({"cmd": "split_layout_grid"}));
    pump_until("grid", 10, || {
        with_engine(|e| e.grid_active(window)) && model().split.len() >= 3
    });
    let gridded = model().split.clone();
    for t in &gridded {
        pump_until("grid pane live", 10, || life(*t) == Lifecycle::Active);
        let v = with_engine(|e| {
            let call = e
                .devtools_call(
                    *t,
                    "Runtime.evaluate",
                    serde_json::json!({"expression": "1+1", "returnByValue": true}),
                )
                .expect("eval");
            wait_devtools(e, call)
        });
        assert_eq!(
            v["result"]["value"], 2,
            "grid pane browser survived the move"
        );
    }
    cmd(serde_json::json!({"cmd": "unsplit"}));
    pump_until("grid cleared", 10, || {
        !with_engine(|e| e.grid_active(window))
    });
    for t in &gridded {
        let v = with_engine(|e| {
            let call = e
                .devtools_call(
                    *t,
                    "Runtime.evaluate",
                    serde_json::json!({"expression": "2+2", "returnByValue": true}),
                )
                .expect("eval");
            wait_devtools(e, call)
        });
        assert_eq!(v["result"]["value"], 4, "browser survived leaving the grid");
    }
    cmd(serde_json::json!({"cmd": "toggle_sidebar_side"}));
    pump_until("sidebar right", 10, || model().sidebar_right);
    cmd(serde_json::json!({"cmd": "toggle_sidebar_side"}));
    cmd(serde_json::json!({"cmd": "unsplit"}));
    //  f. Back on a link-opened tab's first page returns to the opener.
    cmd(serde_json::json!({"cmd": "activate", "tab": a.0}));
    pump_until("opener active", 10, || {
        active_tab() == a && life(a) == Lifecycle::Active
    });
    eval_gesture(a, "window.open('https://d.test/child', '_blank')");
    pump_until("child tab", 10, || active_tab() != a);
    let child = active_tab();
    pump_until("child loads", 10, || {
        url_of(child) == "https://d.test/child"
    });
    cmd(serde_json::json!({"cmd": "back", "tab": child.0}));
    pump_until("back closes child", 10, || {
        !model().contains(child) && active_tab() == a
    });

    //  i. Space routing: a site bound to "Work" opens there.
    cmd(serde_json::json!({"cmd": "switch_workspace", "workspace": model().workspaces[1].id}));
    pump_until("in Work", 10, || model().current == 1);
    cmd(serde_json::json!({"cmd": "new_tab", "text": "b.test/routed"}));
    pump_until("tab in Work", 10, || model().workspaces[1].tabs.len() == 1);
    let routed_tab = model().workspaces[1].tabs[0];
    pump_until("routed tab url", 10, || {
        url_of(routed_tab) == "https://b.test/routed"
    });
    cmd(serde_json::json!({"cmd": "route_site", "tab": routed_tab.0}));
    cmd(serde_json::json!({"cmd": "prev_workspace"}));
    pump_until("back home", 10, || model().current == 0);
    cmd(serde_json::json!({"cmd": "new_tab", "text": "b.test/again"}));
    pump_until("routed to Work", 10, || {
        model().current == 1 && model().workspaces[1].tabs.len() == 2
    });
    cmd(serde_json::json!({"cmd": "prev_workspace"}));
    pump_until("home again", 10, || model().current == 0);
    //  h. Downloads land in the download folder with a safe name.
    let dl_dir = std::env::temp_dir().join(format!("dsurf-dl-{}", std::process::id()));
    with_engine(|e| e.navigate(a, "https://c.test/dl.txt")).expect("download nav");
    pump_until("download saved", 15, || {
        std::fs::read_to_string(dl_dir.join("dsurf test.txt"))
            .is_ok_and(|t| t == "hello from dsurf")
    });
    let _ = std::fs::remove_dir_all(&dl_dir);
    //  j. History records the user's pages (not the agent window's).
    let hist = browser::history_search("b.test");
    assert!(
        hist.iter().any(|u| u.starts_with("https://b.test/")),
        "history: {hist:?}"
    );
    //  k. uBO-style scriptlet conversion in Chromium (fake modules, offline):
    //     registry → converter page → chunks → Shields resources → +js().
    let ubo_dir = std::env::temp_dir()
        .join(format!("dsurf-ubo-{}", std::process::id()))
        .join("ubo");
    std::fs::create_dir_all(&ubo_dir).expect("ubo dir");
    std::fs::write(
        ubo_dir.join("base.js"),
        "export const registeredScriptlets = [];\n\
         export const registerScriptlet = (fn, details) => { details.fn = fn; fn.details = details;\n\
         if (Array.isArray(details.dependencies)) details.dependencies.forEach((f, i, a) => { if (typeof f === 'function') a[i] = f.details.name; });\n\
         registeredScriptlets.push(details); };\n",
    )
    .expect("base");
    std::fs::write(
        ubo_dir.join("scriptlets.js"),
        "import { registerScriptlet } from './base.js';\n\
         function dsurfDep() { return 'dep'; }\n\
         registerScriptlet(dsurfDep, { name: 'dsurf-dep.fn' });\n\
         function dsurfFake(a) { window.__dsurf_fake = a + dsurfDep(); }\n\
         registerScriptlet(dsurfFake, { name: 'dsurf-fake.js', dependencies: [dsurfDep] });\n\
         function isolatedOnly() {}\n\
         registerScriptlet(isolatedOnly, { name: 'isolated.js', world: 'ISOLATED' });\n",
    )
    .expect("scriptlets");
    let _ = browser::UBO_DIR.set(ubo_dir.clone());
    ui_shields.replace_engine(
        dsurf_shields::compile(&["c.test##+js(dsurf-fake, hello)".to_owned()]),
        1,
    );
    browser::UBO_PENDING.store(true, std::sync::atomic::Ordering::SeqCst);
    browser::maybe_assemble_ubo();
    pump_until("uBO scriptlets converted", 15, || {
        ui_shields
            .page_script_for("https://c.test/")
            .is_some_and(|js| {
                js.contains("dsurfFake(\"hello\")") && js.contains("function dsurfDep")
            })
    });
    let _ = std::fs::remove_dir_all(ubo_dir.parent().expect("parent"));
    //     Scriptlets run before the page's own scripts (early doc script).
    with_engine(|e| e.navigate(a, "https://c.test/early")).expect("nav early");
    pump_until("early page", 10, || url_of(a) == "https://c.test/early");
    pump_until("scriptlet ran first", 10, || {
        let v = with_engine(|e| {
            let call = e
                .devtools_call(
                    a,
                    "Runtime.evaluate",
                    serde_json::json!({"expression": "JSON.stringify([window.__early, window.__dsurf_fake, typeof dsurfFake])", "returnByValue": true}),
                )
                .expect("eval");
            wait_devtools(e, call)
        });
        v["result"]["value"]
            .as_str()
            .is_some_and(|x| x.starts_with("[\"hellodep\""))
    });
    //  l. Live folder from a local RSS feed.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            use std::io::{Read, Write};
            let mut buf = [0u8; 2048];
            let _ = stream.read(&mut buf);
            let body = "<rss><channel><item><title>Feed item one</title><link>https://d.test/feed-1</link></item></channel></rss>";
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/rss+xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    cmd(
        serde_json::json!({"cmd": "new_live_folder", "text": format!("http://127.0.0.1:{port}/feed")}),
    );
    pump_until("live folder items", 15, || {
        browser::live_item_urls()
            .iter()
            .any(|u| u == "https://d.test/feed-1")
    });
    assert!(
        model().workspace().folders.iter().any(|f| f.feed.is_some()),
        "live folder in model"
    );
    //  g. Tab mute.
    cmd(serde_json::json!({"cmd": "media_mute", "tab": a.0}));
    pump_until("muted", 10, || with_engine(|e| e.is_audio_muted(a)));
    cmd(serde_json::json!({"cmd": "media_mute", "tab": a.0}));
    pump_until("unmuted", 10, || with_engine(|e| !e.is_audio_muted(a)));

    // 11. Frameless window buttons (sidebar commands). Needs a window
    //     manager; a bare X server (CI's Xvfb) has none, so CI sets
    //     DSURF_SELFTEST_NO_WM=1 to skip it.
    if std::env::var_os("DSURF_SELFTEST_NO_WM").is_none() {
        cmd(serde_json::json!({"cmd": "window_maximize"}));
        pump_until("maximized", 10, || {
            with_engine(|e| e.window_is_maximized(window))
        });
        cmd(serde_json::json!({"cmd": "window_maximize"}));
        pump_until("restored", 10, || {
            with_engine(|e| !e.window_is_maximized(window))
        });
    }

    // 13. Settings, search, Boosts, profiles, shortcuts, mods, space theme,
    //     and the full-page panels (Zen-style UI).
    let eval_str = |tab: dsurf_engine::TabId, js: &str| -> String {
        with_engine(|e| {
            let call = e
                .devtools_call(
                    tab,
                    "Runtime.evaluate",
                    serde_json::json!({"expression": js, "returnByValue": true}),
                )
                .expect("eval");
            wait_devtools(e, call)
        })["result"]["value"]
            .as_str()
            .unwrap_or("")
            .to_owned()
    };
    //  a. Settings fills the content area and its page loads.
    cmd(serde_json::json!({"cmd": "open_settings"}));
    pump_until("settings shown", 10, || {
        with_engine(|e| e.dock_page(window)).as_deref() == Some("settings.html")
    });
    pump_until("settings page ready", 15, || {
        browser::panel_ready_count("settings") > 0
    });
    //  b. Settings change behaviour: a custom search engine.
    cmd(
        serde_json::json!({"cmd": "pref_set", "patch": {"custom_search": "https://d.test/s?q={q}"}}),
    );
    cmd(serde_json::json!({"cmd": "pref_set", "patch": {"search_engine": "custom"}}));
    pump_until("search pref", 10, || {
        prefs::with(|p| p.search_engine == "custom")
    });
    cmd(serde_json::json!({"cmd": "dock_close"}));
    pump_until("settings closed", 10, || {
        with_engine(|e| e.dock_page(window)).is_none()
    });
    cmd(serde_json::json!({"cmd": "activate", "tab": a.0}));
    cmd(serde_json::json!({"cmd": "navigate", "text": "dsurf words", "tab": a.0}));
    pump_until("custom search", 10, || {
        url_of(a) == "https://d.test/s?q=dsurf+words"
    });
    cmd(serde_json::json!({"cmd": "pref_set", "patch": {"search_engine": "duckduckgo"}}));
    //  c. A Boost restyles the site now and on later loads; deleting it undoes it.
    with_engine(|e| e.navigate(a, "https://a.test/boost")).expect("nav boost");
    pump_until("boost page", 10, || url_of(a) == "https://a.test/boost");
    cmd(
        serde_json::json!({"cmd": "boost_set", "host": "a.test", "boost": {"smart_invert": true, "font": "Georgia, serif"}}),
    );
    let boosted = "(() => { const s = document.getElementById('dsurf-boost'); return (s ? 'style ' : 'none ') + getComputedStyle(document.documentElement).filter; })()";
    pump_until("boost live", 10, || {
        eval_str(a, boosted).starts_with("style invert(1)")
    });
    with_engine(|e| e.navigate(a, "https://a.test/boost2")).expect("nav boost2");
    pump_until("boost page 2", 10, || url_of(a) == "https://a.test/boost2");
    pump_until("boost on next load (page hook)", 10, || {
        eval_str(a, boosted).starts_with("style invert(1)")
    });
    cmd(serde_json::json!({"cmd": "boost_delete", "host": "a.test"}));
    pump_until("boost removed", 10, || {
        eval_str(a, boosted).starts_with("none")
    });
    //  d. Profiles: a space bound to a profile has its own cookies.
    let _ = eval_str(
        a,
        "document.cookie = 'dsurf_home=1; path=/'; document.cookie",
    );
    pump_until("home cookie", 10, || {
        eval_str(a, "document.cookie").contains("dsurf_home=1")
    });
    cmd(serde_json::json!({"cmd": "profile_new", "name": "Work"}));
    pump_until("profile created", 10, || {
        prefs::with(|p| p.profiles.iter().any(|x| x.id == "work"))
    });
    let work_ws = model().workspaces[1].id;
    let before: Vec<_> = model().workspace_tabs(work_ws);
    cmd(
        serde_json::json!({"cmd": "set_workspace_profile", "workspace": work_ws, "profile": "work"}),
    );
    pump_until("space profile", 10, || {
        model().workspaces[1].profile == "work"
    });
    let after = model().workspace_tabs(work_ws);
    assert_eq!(before.len(), after.len(), "tabs kept their places");
    assert!(
        before.iter().all(|t| !after.contains(t)),
        "tabs reopened in the profile"
    );
    cmd(serde_json::json!({"cmd": "switch_workspace", "workspace": work_ws}));
    cmd(serde_json::json!({"cmd": "new_tab", "text": "a.test/work"}));
    pump_until("work tab", 10, || {
        model()
            .active()
            .is_some_and(|t| url_of(t) == "https://a.test/work")
    });
    let work_tab = model().active().expect("work tab");
    pump_until("work tab loaded", 10, || {
        eval_str(work_tab, "document.readyState") == "complete"
    });
    assert!(
        !eval_str(work_tab, "document.cookie").contains("dsurf_home"),
        "the Work profile must not see the default profile's cookie"
    );
    cmd(serde_json::json!({"cmd": "set_workspace_profile", "workspace": work_ws, "profile": ""}));
    pump_until("space back on default", 10, || {
        model().workspaces[1].profile.is_empty()
    });
    cmd(serde_json::json!({"cmd": "profile_delete", "id": "work"}));
    pump_until("profile deleted", 10, || {
        prefs::with(|p| p.profiles.is_empty())
    });
    cmd(serde_json::json!({"cmd": "prev_workspace"}));
    pump_until("home after profiles", 10, || model().current == 0);
    //  e. Shortcut rebinding: the new combo runs the command, the old one stops.
    let key = |code: i32, ctrl: bool, shift: bool| {
        browser::accelerator(dsurf_engine_cef::KeyPress {
            key_code: code,
            ctrl,
            shift,
            alt: false,
            meta: false,
        })
    };
    assert_eq!(
        key(0x4F, true, true).as_deref(),
        Some("open_library"),
        "Ctrl+Shift+O by default"
    );
    cmd(
        serde_json::json!({"cmd": "shortcut_set", "command": "open_library", "combo": "Ctrl+Shift+Y"}),
    );
    pump_until("shortcut rebound", 10, || {
        key(0x59, true, true).as_deref() == Some("open_library")
    });
    assert_eq!(key(0x4F, true, true), None, "old combo released");
    assert_eq!(
        key(0x54, true, false).as_deref(),
        Some("new_tab"),
        "other defaults keep working"
    );
    cmd(serde_json::json!({"cmd": "shortcut_reset", "command": ""}));
    //  f. Mods: enabling one serves its CSS to the UI pages.
    cmd(serde_json::json!({"cmd": "mod_toggle", "id": "hide-close", "enabled": true}));
    pump_until("mod css", 10, || {
        browser::ui_file("mods.css")
            .is_some_and(|(b, _)| String::from_utf8_lossy(&b).contains(".tab .close"))
    });
    cmd(serde_json::json!({"cmd": "mod_toggle", "id": "hide-close", "enabled": false}));
    //  g. Space theme from the picker.
    let home_ws = model().workspaces[0].id;
    cmd(
        serde_json::json!({"cmd": "space_theme", "workspace": home_ws, "color": "#3fb68b",
        "theme": {"dots": [{"a": 150, "d": 0.7}], "algo": "triadic", "opacity": 0.5, "texture": 0.3, "mode": "auto"}}),
    );
    pump_until("space theme", 10, || {
        model().workspaces[0].color == "#3fb68b" && model().workspaces[0].theme.contains("triadic")
    });
    cmd(serde_json::json!({"cmd": "window_bg", "color": "#203028"}));
    //  h. Library and Boost pages load in the dock.
    cmd(serde_json::json!({"cmd": "open_library"}));
    pump_until("library ready", 15, || {
        browser::panel_ready_count("library") > 0
    });
    cmd(serde_json::json!({"cmd": "boost_site"}));
    pump_until("boost editor", 10, || {
        with_engine(|e| e.dock_page(window)).as_deref() == Some("boost.html")
    });
    pump_until("boost ready", 15, || {
        browser::panel_ready_count("boost") > 0
    });
    cmd(serde_json::json!({"cmd": "open_welcome"}));
    pump_until("welcome ready", 15, || {
        browser::panel_ready_count("welcome") > 0
    });
    cmd(serde_json::json!({"cmd": "dock_close"}));
    pump_until("dock closed", 10, || {
        with_engine(|e| e.dock_page(window)).is_none()
    });
    cmd(serde_json::json!({"cmd": "activate", "tab": a.0}));

    //  i. Per-profile history: a page visited in a profiled space is kept in
    //     that profile's history only.
    cmd(serde_json::json!({"cmd": "profile_new", "name": "Side"}));
    pump_until("side profile", 10, || {
        prefs::with(|p| p.profiles.iter().any(|x| x.id == "side"))
    });
    let side_ws = model().workspaces[1].id;
    cmd(
        serde_json::json!({"cmd": "set_workspace_profile", "workspace": side_ws, "profile": "side"}),
    );
    pump_until("side space profile", 10, || {
        model().workspaces[1].profile == "side"
    });
    cmd(serde_json::json!({"cmd": "switch_workspace", "workspace": side_ws}));
    cmd(serde_json::json!({"cmd": "new_tab", "text": "a.test/side-only"}));
    pump_until("side page", 10, || {
        model()
            .active()
            .is_some_and(|t| url_of(t) == "https://a.test/side-only")
    });
    pump_until("side history", 10, || {
        browser::history_in("side", "side-only")
            .iter()
            .any(|u| u.ends_with("/side-only"))
    });
    assert!(
        browser::history_in("", "side-only").is_empty(),
        "the default profile must not see the Side profile's history"
    );
    //  j. Bookmarks (Ctrl+Shift+D) belong to the space's profile.
    cmd(serde_json::json!({"cmd": "bookmark_toggle"}));
    pump_until("bookmarked", 10, || {
        browser::bookmark_urls("side")
            .iter()
            .any(|u| u.ends_with("/side-only"))
    });
    assert!(
        !browser::bookmark_urls("")
            .iter()
            .any(|u| u.ends_with("/side-only")),
        "bookmark stays in its profile"
    );
    cmd(serde_json::json!({"cmd": "bookmark_toggle"}));
    pump_until("unbookmarked", 10, || {
        browser::bookmark_urls("side").is_empty()
    });
    cmd(serde_json::json!({"cmd": "set_workspace_profile", "workspace": side_ws, "profile": ""}));
    pump_until("side space back on default", 10, || {
        model().workspaces[1].profile.is_empty()
    });
    cmd(serde_json::json!({"cmd": "profile_delete", "id": "side"}));
    pump_until("side profile deleted", 10, || {
        prefs::with(|p| p.profiles.is_empty())
    });
    cmd(serde_json::json!({"cmd": "prev_workspace"}));
    pump_until("home after side", 10, || model().current == 0);
    //  k. Import from another browser (a fake Chrome profile).
    let fake_home = import_home;
    let now = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs()),
    )
    .unwrap_or(0);
    dsurf_import::write_test_chrome(
        &fake_home,
        &[
            ("Rust", "https://www.rust-lang.org/"),
            ("Bad", "javascript:alert(1)"),
        ],
        &[("https://docs.rs/imported", "Docs", now - 3600)],
    )
    .expect("import fixture");
    // SAFETY: set once on the UI thread before any import worker starts.
    unsafe { std::env::set_var("DSURF_IMPORT_HOME", &fake_home) };
    assert!(
        browser::import_sources()
            .as_array()
            .is_some_and(|a| a.iter().any(|s| s["id"] == "chrome")),
        "fake Chrome found"
    );
    cmd(
        serde_json::json!({"cmd": "import_run", "browser": "chrome", "profile": "Default", "bookmarks": true, "history": true}),
    );
    pump_until("imported bookmarks", 15, || {
        browser::bookmark_urls("")
            .iter()
            .any(|u| u == "https://www.rust-lang.org/")
    });
    pump_until("imported history", 10, || {
        !browser::history_in("", "docs.rs/imported").is_empty()
    });
    assert!(
        !browser::bookmark_urls("")
            .iter()
            .any(|u| u.starts_with("javascript:")),
        "script links are never imported"
    );
    //  k2. Bookmarks bar above the page, shown once there are bookmarks.
    pump_until("bookmarks bar shown", 10, || {
        with_engine(|e| e.topbar_visible(window))
    });
    pump_until("bookmarks bar drew its bookmarks", 10, || {
        browser::topbar_rendered(window) > 0
    });
    cmd(serde_json::json!({"cmd": "toggle_bookmarks_bar"}));
    pump_until("bookmarks bar hidden", 10, || {
        !with_engine(|e| e.topbar_visible(window))
    });
    cmd(serde_json::json!({"cmd": "toggle_bookmarks_bar"}));
    pump_until("bookmarks bar back", 10, || {
        with_engine(|e| e.topbar_visible(window))
    });
    //  k3. Page screenshot saved as PNG into the downloads folder.
    let shots = fake_home.with_file_name("shots");
    let _ = std::fs::remove_dir_all(&shots);
    cmd(
        serde_json::json!({"cmd": "pref_set", "patch": {"download_dir": shots.display().to_string()}}),
    );
    cmd(serde_json::json!({"cmd": "activate", "tab": a.0}));
    cmd(serde_json::json!({"cmd": "screenshot"}));
    pump_until("screenshot saved", 15, || {
        std::fs::read_dir(&shots)
            .into_iter()
            .flatten()
            .flatten()
            .any(|f| std::fs::read(f.path()).is_ok_and(|b| b.starts_with(b"\x89PNG")))
    });
    cmd(serde_json::json!({"cmd": "pref_set", "patch": {"download_dir": ""}}));
    //  m. Private window: separate throwaway profile, no history, not in the
    //     session; closing it discards it.
    let before = browser::window_ids();
    cmd(serde_json::json!({"cmd": "new_private_window", "url": "https://a.test/private-page"}));
    pump_until("private window", 10, || {
        browser::window_ids()
            .iter()
            .any(|w| !before.contains(w) && browser::is_private(*w))
    });
    let pw = *browser::window_ids()
        .iter()
        .find(|w| browser::is_private(**w))
        .expect("private window");
    pump_until("private page loaded", 10, || {
        browser::window_tabs(pw)
            .iter()
            .any(|t| url_of(*t) == "https://a.test/private-page")
    });
    for _ in 0..50 {
        do_message_loop_work();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(
        browser::history_in("", "private-page").is_empty(),
        "private pages stay out of history"
    );
    assert_eq!(
        browser::models().expect("models").len(),
        1,
        "private window not in the session"
    );
    with_engine(|e| e.close_window(pw)).expect("close private");
    pump_until("private window closed", 10, || {
        !browser::window_ids().contains(&pw)
    });
    //  n. Tasks with natural dates come from the page; here the parsed form.
    cmd(serde_json::json!({"cmd": "task_add", "text": "call Anna", "due": 4_102_444_800u64}));
    pump_until("task added", 10, || {
        browser::task_list("")
            .iter()
            .any(|(t, d, _)| t == "call Anna" && *d == 4_102_444_800)
    });
    //  o. Notes are Markdown files in the notes folder.
    let notes = fake_home.with_file_name("notes");
    let _ = std::fs::remove_dir_all(&notes);
    unsafe { std::env::set_var("DSURF_NOTES_DIR", &notes) };
    cmd(
        serde_json::json!({"cmd": "note_save", "name": "", "old": "", "text": "# Trip ideas\n\nLisbon in May"}),
    );
    pump_until("note saved", 10, || {
        std::fs::read_to_string(notes.join("Trip ideas.md")).is_ok_and(|t| t.contains("Lisbon"))
    });
    //  p. Focus round: a blocked site is paused.
    cmd(serde_json::json!({"cmd": "focus_start", "minutes": 5, "sites": ["b.test"]}));
    cmd(serde_json::json!({"cmd": "activate", "tab": a.0}));
    with_engine(|e| e.navigate(a, "https://b.test/fun")).expect("nav focus");
    pump_until("focus pause page", 10, || {
        eval_str(a, "document.title") == "Focus"
    });
    cmd(serde_json::json!({"cmd": "focus_stop"}));
    with_engine(|e| e.navigate(a, "https://a.test/")).expect("nav back");
    pump_until("back after focus", 10, || url_of(a) == "https://a.test/");
    //  q. Save page as MHTML; reader view runs on the page.
    cmd(
        serde_json::json!({"cmd": "pref_set", "patch": {"download_dir": shots.display().to_string()}}),
    );
    cmd(serde_json::json!({"cmd": "save_page"}));
    pump_until("page saved", 15, || {
        std::fs::read_dir(&shots)
            .into_iter()
            .flatten()
            .flatten()
            .any(|f| f.path().extension().is_some_and(|x| x == "mhtml"))
    });
    cmd(serde_json::json!({"cmd": "pref_set", "patch": {"download_dir": ""}}));
    cmd(serde_json::json!({"cmd": "reader_view"}));
    //  r. Tab auto-archive: a regular tab not seen for long enough closes.
    cmd(serde_json::json!({"cmd": "new_tab", "text": "a.test/old-tab"}));
    pump_until("old tab", 10, || {
        model()
            .active()
            .is_some_and(|t| url_of(t) == "https://a.test/old-tab")
    });
    let old = model().active().expect("old tab");
    cmd(serde_json::json!({"cmd": "activate", "tab": a.0}));
    pump_until("away from old tab", 10, || model().active() == Some(a));
    cmd(serde_json::json!({"cmd": "pref_set", "patch": {"archive_after_hours": 12}}));
    pump_until("archive pref", 10, || {
        prefs::with(|p| p.archive_after_hours == 12)
    });
    browser::age_tab(old, 13 * 3600);
    browser::archive_now();
    pump_until("old tab archived", 10, || {
        !model().all_tabs().contains(&old)
    });
    cmd(serde_json::json!({"cmd": "pref_set", "patch": {"archive_after_hours": 0}}));
    //  s. Start page opens for a new tab.
    cmd(serde_json::json!({"cmd": "new_tab"}));
    pump_until("start page", 10, || {
        with_engine(|e| e.dock_page(window)).as_deref() == Some("start.html")
    });
    pump_until("start page ready", 15, || {
        browser::panel_ready_count("start") > 0
    });
    cmd(serde_json::json!({"cmd": "dock_close"}));
    cmd(serde_json::json!({"cmd": "open_hub"}));
    pump_until("hub ready", 15, || browser::panel_ready_count("hub") > 0);
    cmd(serde_json::json!({"cmd": "dock_close"}));
    //  t. A link from another app (dsurf is the default browser) opens as
    //     a tab in the main window; the desktop launcher opens the bar.
    browser::on_command(
        dsurf_engine::WindowId(u64::MAX),
        serde_json::json!({"cmd": "external_open", "urls": ["https://b.test/from-another-app"]})
            .to_string(),
    );
    pump_until("external link", 10, || {
        model()
            .all_tabs()
            .iter()
            .any(|t| url_of(*t) == "https://b.test/from-another-app")
    });
    let ext = *model()
        .all_tabs()
        .iter()
        .find(|t| url_of(**t) == "https://b.test/from-another-app")
        .expect("ext");
    browser::on_command(
        dsurf_engine::WindowId(u64::MAX),
        serde_json::json!({"cmd": "global_launcher"}).to_string(),
    );
    pump_until("launcher bar", 10, || {
        with_engine(|e| e.float_visible(window))
    });
    cmd(serde_json::json!({"cmd": "float_close"}));
    //  u. Dragging a sidebar tab onto the page splits the view.
    cmd(serde_json::json!({"cmd": "unsplit"}));
    cmd(serde_json::json!({"cmd": "activate", "tab": a.0}));
    pump_until("active a", 10, || {
        model().active() == Some(a) && model().split.is_empty()
    });
    browser::on_event(&dsurf_engine::EngineEvent::TabDroppedOnPage {
        onto: a,
        dragged: ext,
    });
    pump_until("drop split", 10, || {
        model().split.contains(&a) && model().split.contains(&ext)
    });
    cmd(serde_json::json!({"cmd": "unsplit"}));
    //  l. Share sheet, icons and font.
    assert!(
        browser::ui_file("icons.js").is_some() && browser::ui_file("inter.woff2").is_some(),
        "icons + font served"
    );
    assert!(
        browser::qr_svg("https://a.test/").is_some_and(|s| s.contains("<svg")),
        "share QR code"
    );
    cmd(serde_json::json!({"cmd": "activate", "tab": a.0}));
    cmd(serde_json::json!({"cmd": "share"}));
    cmd(serde_json::json!({"cmd": "float_close"}));

    // 12. The session keeps workspaces and split view.
    cmd(serde_json::json!({"cmd": "toggle_split"}));
    pump_until("split again", 10, || model().split.len() == 2);
    let m = model();
    let session = with_engine(|e| dsurf_tabs::session::Session::capture_models(e, &[&m]));
    let layout = session.windows[0].layout.clone().expect("layout");
    assert_eq!(layout.workspaces.len(), 2);
    assert_eq!(layout.split.len(), 2);
    println!(
        "dsurf selftest: zen UI ok (sidebar ready, new tab, split, popup→tab, reopen, workspaces, agent typed + denied off-site navigation, vault fill, background task → inbox, MCP doorbell + agent window + click, float bar, glance, zap, folders, rename, pinned reset, stacked split, 2×2 grid, sidebar side, close-on-back, space routing, live folder, history, uBO scriptlet conversion, download, mute, window maximize/restore, settings, custom search, boosts, profile cookie isolation, shortcut rebinding, mods, space theme, library/boost/welcome pages, per-profile history, bookmarks, browser import, bookmarks bar, screenshot, Work canvas, share sheet, private window, tasks, notes, focus, save page, reader, tab archive, start page, links from other apps, desktop launcher, drop-to-split, session layout)"
    );
    with_engine(|e| e.close_window(window)).expect("close");
    browser::uninstall();
}

/// Pump until the DevTools reply for `call` arrives (selftest only).
fn wait_devtools(engine: &mut CefEngine, call: dsurf_engine::CallId) -> serde_json::Value {
    wait_devtools_result(engine, call).unwrap_or(serde_json::Value::Null)
}

/// Like [`wait_devtools`] but keeps the protocol error.
fn wait_devtools_result(
    engine: &mut CefEngine,
    call: dsurf_engine::CallId,
) -> Result<serde_json::Value, String> {
    use std::sync::{Arc as StdArc, Mutex};
    type Slot = StdArc<Mutex<Option<Result<serde_json::Value, String>>>>;
    let slot: Slot = StdArc::new(Mutex::new(None));
    let sink_slot = StdArc::clone(&slot);
    // Other events go on to the browser controller (UI check), which
    // ignores them when it is not installed.
    engine.set_event_sink(Box::new(move |e| match e {
        dsurf_engine::EngineEvent::DevToolsResult {
            call: c, result, ..
        } if c == call => *sink_slot.lock().expect("slot") = Some(result),
        other => browser::on_event(&other),
    }));
    let start = std::time::Instant::now();
    loop {
        if let Some(v) = slot.lock().expect("slot").take() {
            engine.set_event_sink(Box::new(|e| browser::on_event(&e)));
            return v;
        }
        assert!(start.elapsed().as_secs() < 10, "devtools reply timeout");
        do_message_loop_work();
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

/// Request filter that records every decision (selftest only).
struct RecordingFilter {
    inner: dsurf_shields::Shields,
    log: std::sync::Mutex<Vec<(String, dsurf_engine::FilterDecision)>>,
}

impl dsurf_engine::RequestFilter for RecordingFilter {
    fn cosmetic_css(&self, url: &str) -> Option<String> {
        self.inner.cosmetic_css_for(url)
    }

    fn rewrite_navigation(&self, url: &str) -> Option<String> {
        dsurf_engine::RequestFilter::rewrite_navigation(&self.inner, url)
    }

    fn check(
        &self,
        url: &str,
        first_party_url: &str,
        kind: dsurf_engine::ResourceKind,
    ) -> dsurf_engine::FilterDecision {
        let d = self.inner.decide(url, first_party_url, kind);
        self.log
            .lock()
            .expect("log")
            .push((url.to_owned(), d.clone()));
        d
    }
}

/// Shields end-to-end: the offline test page embeds two `ads.test`
/// resources (blocked by the selftest list) and a `cdn.test` image (allowed).
/// Chromium may request a resource more than once (preload scanner), so the
/// check is per URL, not a raw count.
fn shields_check(engine: &mut CefEngine, recorder: &RecordingFilter) {
    use dsurf_engine::FilterDecision::{Allow, Block};
    recorder.log.lock().expect("log").clear();
    let profile = engine
        .load_profile(&ProfileSpec {
            name: "shields-check".into(),
            purpose: dsurf_engine::ProfilePurpose::User,
            storage: dsurf_engine::ProfileStorage::Ephemeral,
        })
        .expect("profile");
    let window = engine.open_window(profile).expect("window");
    let tab = engine
        .open_tab(window, "https://a.test/", TabOptions::default())
        .expect("tab");
    let seen = |url: &str| {
        recorder
            .log
            .lock()
            .expect("log")
            .iter()
            .filter(|(u, _)| u == url)
            .map(|(_, d)| d.clone())
            .collect::<Vec<_>>()
    };
    let wanted = [
        ("https://ads.test/banner.png", Block),
        ("https://ads.test/track.js", Block),
        ("https://cdn.test/logo.png", Allow),
    ];
    let start = std::time::Instant::now();
    while wanted.iter().any(|(u, _)| seen(u).is_empty()) {
        do_message_loop_work();
        std::thread::sleep(std::time::Duration::from_millis(5));
        assert!(
            start.elapsed().as_secs() < 10,
            "shields: missing requests; log = {:?}",
            recorder.log.lock().expect("log")
        );
    }
    for (url, want) in &wanted {
        assert!(
            seen(url).iter().all(|d| d == want),
            "shields: {url} expected {want:?}, got {:?}",
            seen(url)
        );
    }
    // Cosmetic filtering: the `.ad-banner` element must be hidden.
    let mut hidden = false;
    for _ in 0..50 {
        let call = engine
            .devtools_call(
                tab,
                "Runtime.evaluate",
                serde_json::json!({
                    "expression": "getComputedStyle(document.getElementById('ad')).display",
                    "returnByValue": true
                }),
            )
            .expect("evaluate");
        let value = wait_devtools(engine, call);
        if value["result"]["value"] == "none" {
            hidden = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(hidden, "shields: cosmetic rule did not hide .ad-banner");

    // Agent perception: accessibility snapshot with refs, refs resolve to
    // live DOM nodes.
    let call = engine
        .devtools_call(tab, "Accessibility.getFullAXTree", serde_json::json!({}))
        .expect("ax tree");
    let snap = dsurf_agent::snapshot::snapshot(&wait_devtools(engine, call));
    assert!(
        snap.text.contains("heading \"a.test\""),
        "snapshot:\n{}",
        snap.text
    );
    assert!(
        snap.text.contains("link \"next\" [ref="),
        "snapshot:\n{}",
        snap.text
    );
    assert!(
        snap.text.contains("textbox [ref="),
        "snapshot:\n{}",
        snap.text
    );
    let link_ref = snap
        .text
        .lines()
        .find(|l| l.contains("link \"next\""))
        .and_then(|l| l.split("[ref=").nth(1))
        .and_then(|r| r.split(']').next())
        .expect("link ref")
        .to_owned();
    let backend = snap.backend_node(&link_ref).expect("backend id");
    let call = engine
        .devtools_call(
            tab,
            "DOM.resolveNode",
            serde_json::json!({"backendNodeId": backend}),
        )
        .expect("resolve");
    let resolved = wait_devtools(engine, call);
    assert_eq!(
        resolved["object"]["subtype"], "node",
        "ref must resolve: {resolved}"
    );
    println!(
        "dsurf selftest: agent snapshot {} lines, {} refs; {link_ref} resolves to a DOM node",
        snap.text.lines().count(),
        snap.refs.len()
    );

    // Governor page probe: an edited input marks the tab as unsaved.
    let call = engine
        .devtools_call(
            tab,
            "Runtime.evaluate",
            serde_json::json!({"expression": "document.getElementById('q').value = 'half-typed'"}),
        )
        .expect("edit input");
    wait_devtools(engine, call);
    let call = engine
        .devtools_call(tab, "Runtime.evaluate", dsurf_tabs::probe::params())
        .expect("probe");
    let reply = wait_devtools(engine, call);
    let p = dsurf_tabs::probe::apply(&reply, dsurf_tabs::Protection::default());
    assert!(p.unsaved_form && !p.playing_audio, "probe: {reply}");

    // Agent actions: trusted typing into the textbox ref, then a hit-tested
    // click on the link ref that must navigate to d.test.
    agent_actions_check(engine, tab, &snap);

    // Tracking parameters are stripped before the request is sent.
    engine
        .navigate(tab, "https://b.test/page?id=7&utm_source=news&fbclid=abc")
        .expect("navigate");
    let start = std::time::Instant::now();
    loop {
        let url = engine.tab_state(tab).expect("state").current().url.clone();
        if url.starts_with("https://b.test/") {
            assert_eq!(
                url, "https://b.test/page?id=7",
                "tracking params must be stripped"
            );
            break;
        }
        assert!(
            start.elapsed().as_secs() < 10,
            "rewrite: navigation never committed"
        );
        do_message_loop_work();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let blocked = engine.tab_state(tab).expect("state").blocked_requests;
    assert!(blocked >= 2, "tab blocked counter = {blocked}");
    println!(
        "dsurf selftest: shields blocked ads.test (x{blocked}), allowed cdn.test, hid .ad-banner, stripped tracking params; governor probe saw edited form"
    );
    engine.close_window(window).expect("close");
    engine.unload_profile(profile).expect("unload");
}

fn ref_of(snap: &dsurf_agent::snapshot::Snapshot, needle: &str) -> i64 {
    let r = snap
        .text
        .lines()
        .find(|l| l.contains(needle))
        .and_then(|l| l.split("[ref=").nth(1))
        .and_then(|r| r.split(']').next())
        .unwrap_or_else(|| panic!("no ref for {needle}:\n{}", snap.text));
    snap.backend_node(r).expect("backend id")
}

fn agent_actions_check(
    engine: &mut CefEngine,
    tab: dsurf_engine::TabId,
    snap: &dsurf_agent::snapshot::Snapshot,
) {
    use dsurf_agent::actions::{Action, perform};
    let mut cdp = |method: &str, params: serde_json::Value| {
        let call = engine
            .devtools_call(tab, method, params)
            .map_err(|e| e.to_string())?;
        wait_devtools_result(engine, call)
    };
    perform(
        &mut cdp,
        &Action::Type {
            backend: ref_of(snap, "textbox [ref="),
            text: "dsurf agent".into(),
            clear: true,
            submit: false,
        },
    )
    .expect("type");
    let v = cdp(
        "Runtime.evaluate",
        serde_json::json!({"expression": "document.getElementById('q').value", "returnByValue": true}),
    )
    .expect("read value");
    assert_eq!(v["result"]["value"], "dsurf agent", "typed value: {v}");
    let out = perform(
        &mut cdp,
        &Action::Click {
            backend: ref_of(snap, "link \"next\""),
        },
    )
    .expect("click");
    let start = std::time::Instant::now();
    loop {
        let url = engine.tab_state(tab).expect("state").current().url.clone();
        if url == "https://d.test/" {
            break;
        }
        assert!(
            start.elapsed().as_secs() < 10,
            "click did not navigate (url {url})"
        );
        do_message_loop_work();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    println!(
        "dsurf selftest: agent typed into textbox and clicked link at ({:.0},{:.0}) -> d.test",
        out.x, out.y
    );
}

/// Start Shields: load the cached compiled engine now (milliseconds), then
/// refresh stale lists on a background thread and hot-swap the engine.
fn start_shields(root_cache_path: &std::path::Path) -> Arc<dsurf_shields::Shields> {
    let shields = Arc::new(dsurf_shields::Shields::empty());
    let dir = root_cache_path.join("Shields");
    let sources: Vec<_> = dsurf_shields::lists::default_lists().collect();
    let loaded = dsurf_shields::updater::load_cached(&shields, &dir, &sources);
    log(&format!("dsurf shields: {loaded} cached lists loaded"));
    let bg = Arc::clone(&shields);
    let _ = std::thread::Builder::new()
        .name("dsurf-shields-update".into())
        .spawn(move || {
            let sources: Vec<_> = dsurf_shields::lists::default_lists().collect();
            match dsurf_shields::updater::update(
                &bg,
                &dir,
                &sources,
                dsurf_shields::updater::MAX_AGE,
            ) {
                Ok(r) => log(&format!(
                    "dsurf shields: updated {} / unchanged {} / fresh {} / failed {} (recompiled: {})",
                    r.downloaded.len(),
                    r.not_modified.len(),
                    r.fresh.len(),
                    r.failed.len(),
                    r.recompiled
                )),
                Err(e) => log(&format!("dsurf shields: update failed: {e}")),
            }
                        // uBO's scriptlet modules (YouTube and anti-adblock fixes):
            // converted by dsurf's UI once downloaded.
            let assembled = dir.join(dsurf_shields::updater::UBO_ASSEMBLED_FILE).exists();
            match dsurf_shields::updater::update_ubo_modules(&dir, dsurf_shields::updater::MAX_AGE) {
                Ok(fresh) if fresh || !assembled => browser::UBO_PENDING.store(true, std::sync::atomic::Ordering::SeqCst),
                Ok(_) => {}
                Err(e) => log(&format!("dsurf shields: uBO scriptlets: {e}")),
            }
            match dsurf_shields::updater::update_resources(&bg, &dir, dsurf_shields::updater::MAX_AGE) {
                Ok(true) => log("dsurf shields: scriptlet resources updated"),
                Ok(false) => {}
                Err(e) => log(&format!("dsurf shields: scriptlet resources: {e}")),
            }
        });
    shields
}

fn open_first_window(url: Option<&str>, root_cache_path: PathBuf, shields_on: bool) {
    let root_cache_path_for_session = root_cache_path.clone();
    let request_filter: Option<Arc<dyn dsurf_engine::RequestFilter>> = if shields_on {
        Some(start_shields(&root_cache_path))
    } else {
        None
    };
    let mut engine = CefEngine::new(CefEngineConfig {
        root_cache_path,
        chrome_toolbar: true,
        quit_when_last_window_closes: true,
        sandbox_enabled: cfg!(target_os = "windows"),
        serve_test_hosts: false,
        style: TabStyle::Chrome,
        request_filter,
        ui: None,
        accelerators: None,
        download_dir: Some(downloads_dir()),
        page_hook: None,
    });
    engine.set_event_sink(Box::new(|event| {
        if track_layout(&event) {
            schedule_session_save();
        }
        PENDING_EVENTS.with(|q| q.borrow_mut().push(event));
    }));
    let session_path = root_cache_path_for_session
        .join("Session")
        .join("session.json");
    SESSION_PATH.with(|p| *p.borrow_mut() = Some(session_path.clone()));
    let opened = (|| -> dsurf_engine::Result<()> {
        let profile = engine.load_profile(&ProfileSpec::user_default())?;
        // An explicit --url wins; otherwise restore the last session.
        if url.is_none()
            && let Some(session) = dsurf_tabs::session::Session::load(&session_path)
        {
            let restored = session.restore(&mut engine, profile)?;
            if !restored.is_empty() {
                log(&format!(
                    "dsurf: restored {} tabs in {} windows (inactive tabs asleep)",
                    session.tab_count(),
                    restored.len()
                ));
                return Ok(());
            }
        }
        let window = engine.open_window(profile)?;
        engine.open_tab(window, url.unwrap_or(DEFAULT_URL), TabOptions::default())?;
        Ok(())
    })();
    if let Err(e) = opened {
        eprintln!("dsurf: could not open the first window: {e}");
        quit_message_loop();
        return;
    }
    ENGINE.with(|slot| *slot.borrow_mut() = Some(engine));
    schedule_governor();
}

/// Interactive mode with dsurf's own Zen-style UI (Alloy-style views:
/// several tabs per window, split view, sidebar).
fn open_zen_window(url: Option<&str>, root_cache_path: PathBuf, shields_on: bool) {
    prefs::init(root_cache_path.join("prefs.json"));
    let _ = PROFILE_ROOT.set(root_cache_path.clone());
    remove_orphan_profiles(&root_cache_path);
    if prefs::with(|p| p.global_launcher) {
        launcher::start(|| {
            browser::on_command(
                dsurf_engine::WindowId(u64::MAX),
                serde_json::json!({"cmd": "global_launcher"}).to_string(),
            );
        });
    }
    let shields = shields_on.then(|| start_shields(&root_cache_path));
    let sites_path = root_cache_path.join("Shields").join("sites.json");
    if let Some(sh) = &shields {
        let n = sh.load_site_modes(&sites_path);
        if n > 0 {
            log(&format!("dsurf shields: {n} per-site settings loaded"));
        }
    }
    let request_filter: Option<Arc<dyn dsurf_engine::RequestFilter>> = shields
        .clone()
        .map(|s| s as Arc<dyn dsurf_engine::RequestFilter>);
    let mut engine = CefEngine::new(CefEngineConfig {
        root_cache_path: root_cache_path.clone(),
        chrome_toolbar: false,
        quit_when_last_window_closes: true,
        sandbox_enabled: cfg!(target_os = "windows"),
        serve_test_hosts: false,
        style: TabStyle::Alloy,
        request_filter,
        ui: Some(dsurf_engine_cef::UiConfig {
            files: Arc::new(browser::ui_file),
            on_command: Arc::new(browser::on_command),
            width: browser::SIDEBAR_WIDTH,
        }),
        accelerators: Some(Arc::new(browser::accelerator)),
        download_dir: Some(downloads_dir()),
        page_hook: Some(Arc::new(prefs::page_hook)),
    });
    engine.set_event_sink(Box::new(|event| {
        browser::on_event(&event);
        PENDING_EVENTS.with(|q| q.borrow_mut().push(event));
    }));
    let session_path = root_cache_path.join("Session").join("session.json");
    SESSION_PATH.with(|p| *p.borrow_mut() = Some(session_path.clone()));
    let profile = match engine.load_profile(&ProfileSpec::user_default()) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("dsurf: could not load the profile: {e}");
            quit_message_loop();
            return;
        }
    };
    let _ = browser::MODS_PATH.set(root_cache_path.join("chrome").join("dsurf.css"));
    vault::init(&root_cache_path);
    let _ = agent_host::MCP_CONFIG.set(root_cache_path.join("mcp-servers.json"));
    let _ = browser::UBO_DIR.set(root_cache_path.join("Shields").join("ubo"));
    let zap_path = root_cache_path.join("Shields").join("zapped.json");
    if let Some(sh) = &shields {
        sh.load_user_hides(&zap_path);
    }
    let mut state = browser::Browser::new(
        profile,
        shields,
        sites_path,
        root_cache_path.join("agent.json"),
    );
    state.set_zap_path(zap_path);
    state.set_routes_path(root_cache_path.join("Session").join("routes.json"));
    state.set_schedules_path(root_cache_path.join("Session").join("schedules.json"));
    let _ = agent_host::CACHE_PATH.set(root_cache_path.join("agent-cache.json"));
    state.set_mcp_always_path(root_cache_path.join("mcp-clients.json"));
    state.set_history_path(root_cache_path.join("Default").join("dsurf-history.json"));
    state.set_welcome_flag(root_cache_path.join("welcome-done"));
    let mut opened = false;
    let startup = prefs::with(|p| p.startup.clone());
    if url.is_none()
        && startup == "restore"
        && let Some(mut session) = dsurf_tabs::session::Session::load(&session_path)
    {
        if prefs::with(|p| p.restore_pinned_on_start) {
            reset_pinned_in_session(&mut session);
        }
        let saved: Vec<_> = session
            .windows
            .iter()
            .filter(|w| !w.tabs.is_empty())
            .collect();
        // Each space's tabs come back in that space's profile.
        let mut resolve = |e: &mut dyn dsurf_engine::Engine, id: &str| {
            prefs::with(|p| p.profiles.iter().any(|x| x.id == id))
                .then(|| e.load_profile(&prefs::profile_spec(id)).ok())
                .flatten()
        };
        match session.restore_with(&mut engine, profile, &mut resolve) {
            Ok(restored) => {
                for (i, (window, tabs, _active)) in restored.into_iter().enumerate() {
                    let layout = saved
                        .get(i)
                        .and_then(|w| w.layout.clone())
                        .unwrap_or_default();
                    let model = dsurf_tabs::model::Model::from_layout(&layout, &tabs);
                    state.add_window(&mut engine, window, model);
                    opened = true;
                }
                if opened {
                    log(&format!(
                        "dsurf: restored {} tabs (inactive tabs asleep)",
                        session.tab_count()
                    ));
                }
            }
            Err(e) => log(&format!("dsurf: session restore failed: {e}")),
        }
    }
    // `--url=a|b|c` opens several tabs (the first in front), e.g. for the
    // multi-tab RAM benchmark.
    let first = match startup.as_str() {
        "home" => prefs::with(|p| p.home_url.clone()),
        "blank" => "about:blank".to_owned(),
        _ => DEFAULT_URL.to_owned(),
    };
    let mut urls = url.unwrap_or(&first).split('|').filter(|u| !u.is_empty());
    if !opened {
        let Some(window) = state.new_window(&mut engine, urls.next().unwrap_or(&first)) else {
            eprintln!("dsurf: could not open the first window");
            quit_message_loop();
            return;
        };
        for u in urls {
            state.open_background_tab(&mut engine, window, u);
        }
    }
    state.init_prefs(&mut engine);
    ENGINE.with(|slot| *slot.borrow_mut() = Some(engine));
    browser::install(state);
    schedule_governor();
    control::start();
}

/// Settings › Tabs "restore pinned tabs to their pinned URL": rewrite the
/// saved session so those tabs come back (asleep) on their pinned page.
fn reset_pinned_in_session(session: &mut dsurf_tabs::session::Session) {
    for w in &mut session.windows {
        let Some(layout) = &w.layout else { continue };
        for (i, url) in &layout.pinned_urls {
            if let Some(t) = w.tabs.get_mut(*i) {
                t.history = vec![dsurf_engine::HistoryEntry {
                    url: url.clone(),
                    title: String::new(),
                }];
                t.index = 0;
            }
        }
    }
}

fn schedule_governor() {
    let mut task = GovernorTick::new();
    post_delayed_task(ThreadId::UI, Some(&mut task), GOVERNOR_INTERVAL_MS);
}

/// One governor round: drain events, read memory pressure, apply actions.
fn governor_tick() {
    let now = std::time::Instant::now();
    let events: Vec<_> = PENDING_EVENTS.with(|q| std::mem::take(&mut *q.borrow_mut()));
    let pressure = dsurf_tabs::sysmem::current_pressure().unwrap_or(dsurf_tabs::Pressure::None);
    let actions = ENGINE.with(|slot| {
        let mut slot = slot.borrow_mut();
        let engine = slot.as_mut()?;
        GOVERNOR.with(|g| {
            let mut g = g.borrow_mut();
            for e in &events {
                g.observe(e, now);
                // Fold page-probe replies into protections.
                if let dsurf_engine::EngineEvent::DevToolsResult {
                    call,
                    result: Ok(v),
                    ..
                } = e
                    && let Some(tab) = PROBES.with(|p| p.borrow_mut().remove(call))
                {
                    let updated = dsurf_tabs::probe::apply(v, g.protection(tab));
                    g.set_protection(tab, updated);
                }
            }
            let tabs = g.known_tabs();
            let actions = g.tick(engine, &tabs, now, pressure);
            // Probe hidden tabs for audio / edited forms before their freeze
            // deadline. Frozen and asleep tabs cannot run scripts.
            for &tab in &tabs {
                if engine
                    .tab_state(tab)
                    .is_ok_and(|s| s.lifecycle == dsurf_engine::Lifecycle::Hidden)
                    && let Ok(call) =
                        engine.devtools_call(tab, "Runtime.evaluate", dsurf_tabs::probe::params())
                {
                    PROBES.with(|p| p.borrow_mut().insert(call, tab));
                }
            }
            Some(actions)
        })
    });
    if let Some(actions) = actions
        && !actions.is_empty()
    {
        log(&format!("dsurf governor ({pressure:?}): {actions:?}"));
    }
}

wrap_task! {
    struct GovernorTick;

    impl Task {
        fn execute(&self) {
                                    governor_tick();
            browser::tick_schedules();
            browser::maybe_assemble_ubo();
            if ENGINE.with(|e| e.borrow().is_some()) {
                schedule_governor();
            }
        }
    }
}

wrap_app! {
    struct DsurfApp {
        ready: Arc<AtomicBool>,
        mode: Mode,
        url: String,
        root_cache_path: PathBuf,
        shields_on: bool,
        chrome_ui: bool,
    }

    impl App {
        fn on_before_command_line_processing(
            &self,
            process_type: Option<&CefString>,
            command_line: Option<&mut CommandLine>,
        ) {
            // Browser process only (empty process type).
            if process_type.is_some_and(|t| !t.to_string().is_empty()) {
                return;
            }
            let Some(cmd) = command_line else { return };
            let name = CefString::from("disable-features");
            // Merge with any existing list: a second switch would replace it.
            let existing = CefString::from(&cmd.switch_value(Some(&name))).to_string();
            let mut features: Vec<String> = existing
                .split(',')
                .filter(|f| !f.is_empty())
                .map(str::to_owned)
                .collect();
            features.extend(DISABLED_FEATURES.iter().map(|f| (*f).to_owned()));
            if dsurf_tabs::sysmem::physical_memory().is_some_and(|(total, _)| total < LOW_RAM_BYTES) {
                features.push("SpareRendererForSitePerProcess".to_owned());
            }
            cmd.append_switch_with_value(Some(&name), Some(&CefString::from(features.join(",").as_str())));
        }

        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(DsurfBrowserProcessHandler::new(
                self.ready.clone(),
                self.mode,
                self.url.clone(),
                self.root_cache_path.clone(),
                self.shields_on,
                self.chrome_ui,
            ))
        }
    }
}

/// Web addresses among the plain (non-switch) command-line arguments.
fn url_args(cmd_line: &CommandLine) -> Vec<String> {
    let mut list = CefStringList::new();
    cmd_line.arguments(Some(&mut list));
    list.into_iter()
        .map(|a| a.trim().to_owned())
        .filter(|a| {
            a.starts_with("https://") || a.starts_with("http://") || a.starts_with("file:///")
        })
        .take(20)
        .collect()
}

wrap_browser_process_handler! {
    struct DsurfBrowserProcessHandler {
        ready: Arc<AtomicBool>,
        mode: Mode,
        url: String,
        root_cache_path: PathBuf,
        shields_on: bool,
        chrome_ui: bool,
    }

    impl BrowserProcessHandler {
        fn on_already_running_app_relaunch(
            &self,
            command_line: Option<&mut CommandLine>,
            _current_directory: Option<&CefString>,
        ) -> ::std::os::raw::c_int {
            // dsurf launched again (a link from another app): open it here.
            let urls = command_line.map(|c| url_args(c)).unwrap_or_default();
            browser::on_command(
                dsurf_engine::WindowId(u64::MAX),
                serde_json::json!({"cmd": "external_open", "urls": urls}).to_string(),
            );
            1
        }

        fn on_context_initialized(&self) {
            self.ready.store(true, Ordering::SeqCst);
            if self.mode == Mode::Interactive {
                let url = Some(self.url.as_str()).filter(|u| !u.is_empty());
                if self.chrome_ui {
                    open_first_window(url, self.root_cache_path.clone(), self.shields_on);
                } else {
                    open_zen_window(url, self.root_cache_path.clone(), self.shields_on);
                }
            }
        }
    }
}

/// Windows entry, called by CEF's `bootstrap.exe` with the sandbox set up.
///
/// # Safety
/// Called by `bootstrap.exe` with a valid module handle and sandbox pointer.
#[cfg(target_os = "windows")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn RunWinMain(
    instance: sys::HINSTANCE,
    _command_line: *const u8,
    _command_show: i32,
    sandbox_info: *mut u8,
) -> i32 {
    init_cef_api();
    let main_args = MainArgs { instance };
    let args = args::Args::from(main_args);
    let Some(cmd_line) = args.as_cmd_line() else {
        return 1;
    };
    run(args.as_main_args(), &cmd_line, sandbox_info)
}
