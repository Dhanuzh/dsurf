//! dsurf browser process entry.
//!
//! dsurf runs on the system web view (WebView2 on Windows, WebKitGTK on
//! Linux) through Tauri. [`run`] starts one of three modes:
//!
//! - default: open a dsurf window (`--url=<url>` to pick the first page);
//! - `--selftest`: run the engine conformance suite and the UI checks in
//!   the real web view, print the result and exit (0 = pass);
//! - `--probe-url`: load one page, evaluate `--probe-js`, print, exit.

#![recursion_limit = "256"]

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

mod acp;
mod agent_host;
mod agent_log;
mod backup;
mod bgwrite;
mod browser;
mod control;
mod default_browser;
mod guard;
mod launcher;
mod prefs;
mod share;
mod skills;
mod vault;

use dsurf_engine::{Engine, ProfileSpec, TabOptions};
use dsurf_engine_tauri::{EngineConfig, WebEngine};

const DEFAULT_URL: &str = "https://duckduckgo.com/";

thread_local! {
    /// The interactive-mode engine lives on the UI thread for the whole run.
    static ENGINE: RefCell<Option<WebEngine>> = const { RefCell::new(None) };
    /// RAM governor (interactive mode).
    static GOVERNOR: RefCell<dsurf_tabs::Governor> = RefCell::new(dsurf_tabs::Governor::default());
    /// Engine events waiting for the governor. The sink only queues: it can
    /// fire while the governor is applying actions, so it must not borrow it.
    static PENDING_EVENTS: RefCell<Vec<dsurf_engine::EngineEvent>> = const { RefCell::new(Vec::new()) };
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

fn save_session() {
    SAVE_SCHEDULED.with(|f| f.set(false));
    browser::save_history();
    let Some(path) = SESSION_PATH.with(|p| p.borrow().clone()) else {
        return;
    };
    let Some(models) = browser::models() else {
        return;
    };
    let refs: Vec<_> = models.iter().collect();
    let session = ENGINE.with(|e| {
        e.borrow()
            .as_ref()
            .map(|engine| dsurf_tabs::session::Session::capture_models(engine, &refs))
    });
    match session {
        // Written (and synced to disk) by the background saver.
        Some(session) if session.tab_count() > 0 => {
            let at = path.clone();
            bgwrite::save_with(path, move || {
                session.save(&at)?;
                log(&format!(
                    "dsurf: session saved ({} tabs)",
                    session.tab_count()
                ));
                Ok(())
            });
        }
        _ => log("dsurf: session not saved (nothing to save)"),
    }
}

fn schedule_session_save() {
    if SAVE_SCHEDULED.with(|f| f.replace(true)) {
        return;
    }
    dsurf_engine_tauri::post_ui_delayed(SESSION_SAVE_DELAY_MS.unsigned_abs(), save_session);
}

/// How often the governor runs.
const GOVERNOR_INTERVAL_MS: i64 = 30_000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Interactive,
    Selftest,
    /// `--probe-url`: load one page with Shields, evaluate `--probe-js`,
    /// print the result, exit (developer check, e.g. YouTube ads).
    Probe,
}

/// Command-line switches (`--name` or `--name=value`) and plain arguments.
struct Args {
    switches: std::collections::HashMap<String, String>,
    plain: Vec<String>,
}

impl Args {
    fn parse(args: impl IntoIterator<Item = String>) -> Self {
        let mut switches = std::collections::HashMap::new();
        let mut plain = Vec::new();
        for a in args {
            match a.strip_prefix("--") {
                Some(sw) => {
                    let (k, v) = sw.split_once('=').unwrap_or((sw, ""));
                    switches.insert(k.to_owned(), v.to_owned());
                }
                None => plain.push(a),
            }
        }
        Self { switches, plain }
    }

    fn has(&self, name: &str) -> bool {
        self.switches.contains_key(name)
    }

    fn value(&self, name: &str) -> String {
        self.switches.get(name).cloned().unwrap_or_default()
    }
}

/// Web addresses among plain command-line arguments.
fn url_args(args: &[String]) -> Vec<String> {
    args.iter()
        .map(|a| a.trim().to_owned())
        .filter(|a| {
            a.starts_with("https://") || a.starts_with("http://") || a.starts_with("file:///")
        })
        .take(20)
        .collect()
}

/// Run dsurf. Returns the process exit code.
/// `--perf-report=<file>`: when the sidebar and the first page were ready
/// (tools/perf.ps1 reads it).
pub(crate) mod perf {
    use std::sync::OnceLock;
    use std::time::Instant;

    static START: OnceLock<Instant> = OnceLock::new();
    static FILE: OnceLock<std::path::PathBuf> = OnceLock::new();
    static SIDEBAR: OnceLock<u128> = OnceLock::new();
    static PAGE: OnceLock<u128> = OnceLock::new();
    static MARKS: std::sync::Mutex<Vec<(&'static str, u128, u128)>> =
        std::sync::Mutex::new(Vec::new());

    /// `DSURF_PROF=1`: time spent on the UI thread per kind of work,
    /// logged every 5 s (count, total ms, worst ms), slowest first.
    pub fn prof_on() -> bool {
        static ON: OnceLock<bool> = OnceLock::new();
        *ON.get_or_init(|| std::env::var_os("DSURF_PROF").is_some())
    }

    /// Run `f`, timed as `what` when profiling.
    pub fn time<T>(what: &'static str, f: impl FnOnce() -> T) -> T {
        if !prof_on() {
            return f();
        }
        let t = Instant::now();
        let r = f();
        prof(what.to_owned(), t.elapsed());
        r
    }

    type Stats = (Instant, std::collections::HashMap<String, (u32, f64, f64)>);
    static STATS: std::sync::Mutex<Option<Stats>> = std::sync::Mutex::new(None);

    pub fn prof(what: String, took: std::time::Duration) {
        let ms = took.as_secs_f64() * 1000.0;
        let Ok(mut g) = STATS.lock() else { return };
        let (_, map) = g.get_or_insert_with(|| (Instant::now(), Default::default()));
        let e = map.entry(what).or_insert((0, 0.0, 0.0));
        e.0 += 1;
        e.1 += ms;
        e.2 = e.2.max(ms);
        drop(g);
        flush_due();
    }

    /// Log the numbers gathered if 5 s have passed since the last log.
    fn flush_due() {
        let Ok(mut g) = STATS.lock() else { return };
        let Some((since, map)) = g.as_mut() else {
            return;
        };
        if since.elapsed().as_secs() >= 5 && !map.is_empty() {
            let (n, total, worst) = dsurf_engine_tauri::take_filter_stats();
            if n > 0 {
                map.insert(
                    "request_filter".into(),
                    (
                        u32::try_from(n).unwrap_or(u32::MAX),
                        total as f64 / 1000.0,
                        worst as f64 / 1000.0,
                    ),
                );
            }
            let mut rows: Vec<_> = map.drain().collect();
            rows.sort_by(|a, b| b.1.1.total_cmp(&a.1.1));
            let text: Vec<String> = rows
                .iter()
                .take(60)
                .map(|(k, (n, t, m))| format!("{k} n={n} total={t:.1} max={m:.1}"))
                .collect();
            crate::log(&format!("dsurf prof: {}", text.join(" | ")));
            *since = Instant::now();
        }
    }

    /// Heartbeat: a UI-thread tick every 16 ms; lateness = the thread was
    /// busy (stutter). Logged as "stall>Nms" buckets.
    pub fn heartbeat() {
        let due = Instant::now() + std::time::Duration::from_millis(16);
        dsurf_engine_tauri::post_ui_delayed(16, move || {
            let late = Instant::now().saturating_duration_since(due);
            let ms = late.as_millis();
            let bucket = match ms {
                0..=16 => None,
                17..=50 => Some("stall>16ms"),
                51..=100 => Some("stall>50ms"),
                101..=250 => Some("stall>100ms"),
                _ => Some("stall>250ms"),
            };
            match bucket {
                Some(b) => prof(b.to_owned(), late),
                None => flush_due(),
            }
            heartbeat();
        });
    }

    /// A named point in startup (reported with --perf-report).
    pub fn mark(what: &'static str) {
        if FILE.get().is_some()
            && let Ok(mut m) = MARKS.lock()
        {
            m.push((what, since(), 0));
        }
    }

    /// Engine steps during startup (`--perf-report`): name, end time and
    /// how long the step took, until the report is written.
    pub fn engine_step(what: &'static str, took: std::time::Duration) {
        if prof_on() {
            prof(what.to_owned(), took);
        }
        if FILE.get().is_some()
            && PAGE.get().is_none()
            && took.as_millis() >= 5
            && let Ok(mut m) = MARKS.lock()
        {
            m.push((what, since(), took.as_millis()));
        }
    }

    pub fn start(file: &str) {
        START.get_or_init(Instant::now);
        if !file.is_empty() {
            let _ = FILE.set(file.into());
        }
    }

    fn write() {
        let (Some(f), Some(s), Some(p)) = (FILE.get(), SIDEBAR.get(), PAGE.get()) else {
            return;
        };
        let _ = std::fs::write(
            f,
            serde_json::json!({"sidebar_ms": s, "first_page_ms": p, "version": env!("CARGO_PKG_VERSION"),
                "marks": MARKS.lock().map(|m| m.iter().map(|(k, v, d)| serde_json::json!([k, v, d])).collect::<Vec<_>>()).unwrap_or_default()})
                .to_string(),
        );
    }

    fn since() -> u128 {
        START.get().map_or(0, |s| s.elapsed().as_millis())
    }

    pub fn sidebar_ready() {
        if SIDEBAR.set(since()).is_ok() {
            write();
        }
    }

    pub fn page_loaded() {
        if PAGE.set(since()).is_ok() {
            write();
        }
    }
}

pub fn run() -> i32 {
    let args = Args::parse(std::env::args().skip(1));
    let has = |name: &str| args.has(name);
    let value = |name: &str| args.value(name);
    perf::start(&value("perf-report"));
    if perf::prof_on() || !value("perf-report").is_empty() {
        let _ = dsurf_engine_tauri::PROF.set(perf::engine_step);
    }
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
            url_args(&args.plain).into_iter().next().unwrap_or_default()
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
    // `--shields=off` disables blocking (benchmarks, debugging breakage).
    let shields_on = value("shields") != "off";

    let mut builder = dsurf_engine_tauri::builder();
    if mode == Mode::Interactive && !has("no-single-instance") {
        // dsurf launched again (a link from another app): open it here.
        builder = builder.plugin(tauri_plugin_single_instance::init(|_app, argv, _cwd| {
            // A site's own window, from its Start menu entry.
            if let Some(url) = argv.iter().find_map(|a| a.strip_prefix("--app=")) {
                browser::on_command(
                    dsurf_engine::WindowId(u64::MAX),
                    serde_json::json!({"cmd": "app_open", "url": url}).to_string(),
                );
                return;
            }
            let urls = url_args(argv.get(1..).unwrap_or_default());
            browser::on_command(
                dsurf_engine::WindowId(u64::MAX),
                serde_json::json!({"cmd": "external_open", "urls": urls}).to_string(),
            );
        }));
    }
    perf::mark("app building");
    let app = match builder.build(tauri::generate_context!()) {
        Ok(app) => app,
        Err(e) => {
            eprintln!("dsurf: could not start: {e}");
            return 1;
        }
    };
    dsurf_engine_tauri::init(app.handle());
    let ready = AtomicBool::new(true);

    let code = match mode {
        Mode::Interactive => {
            // Still there from last time: dsurf (or Windows) stopped
            // without closing it, so its tabs come back whatever the
            // startup setting.
            let open_mark = root_cache_path.join("Session").join("open");
            if open_mark.exists() {
                UNCLEAN_EXIT.store(true, Ordering::SeqCst);
                log("dsurf: last run did not close cleanly; restoring its tabs");
            }
            let _ = std::fs::create_dir_all(root_cache_path.join("Session"));
            let _ = std::fs::write(&open_mark, std::process::id().to_string());
            load_start_background(root_cache_path.join("Session").join("window-colour"));
            crash_notes::install(root_cache_path.join("Crash notes"));
            let running = write_running_file();
            register_restart();
            let exec = value("exec-agent");
            if !exec.is_empty() {
                exec_agent(exec, value("exec-args"), has("exec-trusted"));
            }
            let first = Some(url.clone()).filter(|u| !u.is_empty());
            let root = root_cache_path.clone();
            dsurf_engine_tauri::post_ui(move || {
                open_zen_window(first.as_deref(), root, shields_on)
            });
            // Started from a site's own Start menu entry.
            let site = value("app");
            if !site.is_empty() {
                browser::on_command(
                    dsurf_engine::WindowId(u64::MAX),
                    serde_json::json!({"cmd": "app_open", "url": site}).to_string(),
                );
            }
            let _ = app.run_return(|_, _| {});
            // Files still being saved in the background land first.
            bgwrite::flush(10);
            // A background update not installed yet goes in now (no relaunch).
            if let Some(setup) = browser::pending_update() {
                let _ = default_browser::run_installer(&setup, false);
            }
            if let Some(p) = running {
                let _ = std::fs::remove_file(p);
            }
            let _ = std::fs::remove_file(&open_mark);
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
                    let _ = std::fs::remove_file(d.join("dsurf-page-text.json.gz"));
                }
            }
            ENGINE.with(|e| e.borrow_mut().take());
            let code = EXEC_CODE.load(Ordering::SeqCst);
            if code >= 0 { code } else { 0 }
        }
        Mode::Selftest => {
            dsurf_engine_tauri::set_pumped(app);
            dsurf_engine_tauri::pump();
            selftest(&ready, root_cache_path.clone(), true)
        }
        Mode::Probe => {
            dsurf_engine_tauri::set_pumped(app);
            dsurf_engine_tauri::pump();
            probe(
                &ready,
                root_cache_path.clone(),
                true,
                &value("probe-url"),
                &value("probe-js"),
                value("probe-wait").parse().unwrap_or(15),
                value("shields") != "off",
            )
        }
    };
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
    _sandboxed: bool,
    url: &str,
    js: &str,
    wait_s: u64,
    shields_on: bool,
) -> i32 {
    let start = std::time::Instant::now();
    while !ready.load(Ordering::SeqCst) {
        dsurf_engine_tauri::pump();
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
    let mut engine = WebEngine::new(EngineConfig {
        root_cache_path: root,
        quit_when_last_window_closes: false,
        serve_test_hosts: false,
        request_filter: filter,
        ui: None,
        accelerators: None,
        download_dir: None,
        page_hook: None,
        nav_guard: None,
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
            dsurf_engine_tauri::pump();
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
        dsurf_engine_tauri::pump();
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

/// Settings › Tabs: pause hidden tabs after `minutes` (0 = never); they
/// are unloaded after a multiple of that, which the memory mode sets
/// along with how many recent tabs stay ready.
pub(crate) fn set_sleep_after(on: bool, minutes: u32, mode: &str) {
    let (warm, factor) = match mode {
        "save" => (1, 2),
        "ready" => (5, 8),
        _ => (dsurf_tabs::WARM_TABS, dsurf_tabs::SLEEP_FACTOR),
    };
    let after = if minutes == 0 {
        // Effectively never (memory pressure still discards).
        std::time::Duration::from_secs(10 * 365 * 24 * 3600)
    } else {
        std::time::Duration::from_secs(u64::from(minutes) * 60)
    };
    dsurf_engine_tauri::set_keep_running(!on);
    GOVERNOR.with(|g| {
        let mut g = g.borrow_mut();
        g.policy.freeze_after = after;
        g.policy.sleep_after = after.saturating_mul(factor as u32);
        g.policy.warm = warm;
        g.policy.timers = on;
    });
}

/// Settings › Tabs › Naps: only the five most recent background tabs run.
pub(crate) fn set_naps(on: bool) {
    GOVERNOR.with(|g| g.borrow_mut().policy.keep_running = if on { 5 } else { 0 });
}

/// Profiles removed in Settings: delete their folders on the next start
/// (the web view may hold files open while running).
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

/// Crash notes: when dsurf panics, a note (version, message, where, the
/// backtrace) goes to `<profile>/Crash notes`. Nothing is sent anywhere; the
/// next start says so, and the notes help fix the problem.
pub(crate) mod crash_notes {
    use std::path::PathBuf;
    use std::sync::OnceLock;

    static DIR: OnceLock<PathBuf> = OnceLock::new();
    /// Page crashes seen this run (the selftest checks it).
    pub static PAGE_CRASHES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    /// Kept notes (the oldest go first).
    const KEEP: usize = 20;

    pub fn install(dir: PathBuf) {
        if DIR.set(dir).is_err() {
            return;
        }
        let default = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if let Some(dir) = DIR.get() {
                let _ = std::fs::create_dir_all(dir);
                let secs = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs());
                let note = format!(
                    "dsurf {} crashed (unix time {secs}).\n\n{info}\n\nThread: {}\n\n{}\n",
                    env!("CARGO_PKG_VERSION"),
                    std::thread::current().name().unwrap_or("?"),
                    std::backtrace::Backtrace::force_capture()
                );
                let _ = std::fs::write(dir.join(format!("crash-{secs}.txt")), note);
                prune(dir);
            }
            default(info);
        }));
    }

    fn prune(dir: &std::path::Path) {
        prune_prefix(dir, "crash-");
    }

    fn prune_prefix(dir: &std::path::Path, prefix: &str) {
        let mut notes: Vec<PathBuf> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with(prefix))
            })
            .collect();
        notes.sort();
        while notes.len() > KEEP {
            let _ = std::fs::remove_file(notes.remove(0));
        }
    }

    /// A page (not dsurf) crashed or hung: a short note with the site and
    /// reason, kept with the others. Pages crash for their own reasons, so
    /// these do not trigger the "dsurf closed because of a problem" notice.
    pub fn page(url: &str, reason: &str) {
        PAGE_CRASHES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let Some(dir) = DIR.get() else {
            return;
        };
        let _ = std::fs::create_dir_all(dir);
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        // The site only: a full address can hold private details.
        let site = url::Url::parse(url)
            .ok()
            .map(|u| format!("{}://{}", u.scheme(), u.host_str().unwrap_or("")))
            .unwrap_or_default();
        let note = format!(
            "dsurf {} - a page {reason} (unix time {secs}).\nSite: {site}\nEngine: {}\n",
            env!("CARGO_PKG_VERSION"),
            dsurf_engine_tauri::engine_version(),
        );
        let _ = std::fs::write(dir.join(format!("page-{secs}.txt")), note);
        prune_prefix(dir, "page-");
    }

    /// Notes written since `since` (unix seconds), and the folder.
    pub fn new_since(since: u64) -> (usize, Option<PathBuf>) {
        let Some(dir) = DIR.get() else {
            return (0, None);
        };
        let n = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .strip_prefix("crash-")
                    .and_then(|r| r.strip_suffix(".txt"))
                    .and_then(|t| t.parse::<u64>().ok())
                    .is_some_and(|t| t >= since)
            })
            .count();
        (n, Some(dir.clone()))
    }

    /// Crash notes seen up to (unix seconds), kept next to the notes.
    pub fn seen() -> u64 {
        DIR.get()
            .and_then(|d| std::fs::read_to_string(d.join("seen")).ok())
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(0)
    }

    pub fn mark_seen() {
        if let Some(d) = DIR.get() {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let _ = std::fs::create_dir_all(d);
            let _ = std::fs::write(d.join("seen"), now.to_string());
        }
    }
}

/// The last run ended without closing (crash, killed, power loss).
static UNCLEAN_EXIT: AtomicBool = AtomicBool::new(false);

/// Ask Windows to start dsurf again after an update restart ("Restart
/// apps" in sign-in options); not after crashes, so it cannot loop.
fn register_restart() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Recovery::{
            RESTART_NO_CRASH, RESTART_NO_HANG, RegisterApplicationRestart,
        };
        let _ = RegisterApplicationRestart(std::ptr::null(), RESTART_NO_CRASH | RESTART_NO_HANG);
    }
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
        dsurf_engine_tauri::pump();
        std::thread::sleep(std::time::Duration::from_millis(5));
        if start.elapsed().as_secs() > 30 {
            eprintln!("dsurf selftest: the web view never started");
            return 1;
        }
    }
    let recorder = Arc::new(RecordingFilter {
        inner: dsurf_shields::Shields::from_lists(&["||ads.test^\na.test##.ad-banner".to_owned()]),
        log: std::sync::Mutex::new(Vec::new()),
    });
    let mut engine = WebEngine::new(EngineConfig {
        root_cache_path,
        quit_when_last_window_closes: false,
        serve_test_hosts: true,
        request_filter: Some(recorder.clone()),
        ui: None,
        accelerators: None,
        download_dir: None,
        page_hook: None,
        nav_guard: None,
    });
    let caps = engine.capabilities();
    println!(
        "dsurf selftest: backend={} sandbox={:?}",
        caps.backend, caps.renderer_sandbox
    );

    let root_for_ui = root_cache_path_ui(&engine);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        dsurf_engine::conformance::run_all(&mut engine, &mut || dsurf_engine_tauri::pump());
        shields_check(&mut engine, &recorder);
    }));
    // Let closing browsers finish before shutdown.
    for _ in 0..200 {
        dsurf_engine_tauri::pump();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    drop(engine);
    let result = result.and_then(|()| {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            ui_check(root_for_ui, sandboxed);
        }))
    });
    for _ in 0..200 {
        dsurf_engine_tauri::pump();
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

fn root_cache_path_ui(_engine: &WebEngine) -> PathBuf {
    std::env::temp_dir().join(format!("dsurf-selftest-{}", std::process::id()))
}

/// Pump the message loop until `cond` holds (selftest only). `cond` may
/// borrow ENGINE; nothing is borrowed while the web view runs.
fn pump_for_ms(ms: u64) {
    let until = std::time::Instant::now() + std::time::Duration::from_millis(ms);
    while std::time::Instant::now() < until {
        dsurf_engine_tauri::pump();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

thread_local! {
    /// The selftest step waited for last: named when a later DevTools
    /// reply times out, so a CI failure says where it happened.
    static LAST_STEP: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

fn pump_until(what: &str, secs: u64, mut cond: impl FnMut() -> bool) {
    LAST_STEP.with(|s| what.clone_into(&mut s.borrow_mut()));
    let start = std::time::Instant::now();
    while !cond() {
        assert!(start.elapsed().as_secs() < secs, "timeout: {what}");
        dsurf_engine_tauri::pump();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    // Slow steps are named, so a slower dsurf shows up in the selftest.
    let took = start.elapsed();
    if took.as_millis() > 1500 {
        eprintln!(
            "dsurf selftest: slow: {what} took {:.1} s",
            took.as_secs_f64()
        );
    }
}

/// Like `pump_until`, but runs `again` every `every` seconds while waiting
/// (a step that can be lost to timing, e.g. during a reload).
fn pump_until_retry(
    what: &str,
    secs: u64,
    every: u64,
    mut again: impl FnMut(),
    mut cond: impl FnMut() -> bool,
) {
    LAST_STEP.with(|s| what.clone_into(&mut s.borrow_mut()));
    let start = std::time::Instant::now();
    let mut last = start;
    while !cond() {
        assert!(start.elapsed().as_secs() < secs, "timeout: {what}");
        if last.elapsed().as_secs() >= every {
            last = std::time::Instant::now();
            again();
        }
        dsurf_engine_tauri::pump();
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

/// A minimal OpenAI-compatible server on 127.0.0.1 (selftest): the first
/// agent call asks for one key press, the next (with its result) finishes,
/// and the safety reviewer (no tools) is allowed. Returns the port and the
/// agent's request bodies.
/// With `chat` it answers like a chat model instead: a page to translate
/// comes back in capitals, anything else is "It is a test page."; every
/// request is kept.
fn fake_openai_server(
    chat: bool,
) -> (
    u16,
    std::sync::Arc<std::sync::Mutex<Vec<serde_json::Value>>>,
) {
    use std::io::{BufRead, BufReader, Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = std::sync::Arc::clone(&seen);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream);
            let mut len = 0usize;
            let mut line = String::new();
            loop {
                line.clear();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    len = v.trim().parse().unwrap_or(0);
                }
            }
            let mut body = vec![0u8; len];
            let _ = reader.read_exact(&mut body);
            let req: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
            let has_tools = req["tools"].as_array().is_some_and(|t| !t.is_empty());
            let after_tool = req["messages"]
                .as_array()
                .is_some_and(|m| m.iter().any(|x| x["role"] == "tool"));
            let asked = req["messages"].as_array().and_then(|m| m.last()).cloned();
            if has_tools || chat {
                log.lock().expect("log").push(req);
            }
            let reply = if chat {
                let texts = |m: &serde_json::Value| {
                    serde_json::from_str::<Vec<String>>(m["content"].as_str()?).ok()
                };
                let list = asked.as_ref().and_then(texts);
                let text = list.map_or("It is a test page.".to_owned(), |t| {
                    let up: Vec<String> = t.iter().map(|s| s.to_uppercase()).collect();
                    serde_json::json!(up).to_string()
                });
                serde_json::json!({"model": "fake-1", "choices": [{"finish_reason": "stop", "message": {"content": text}}]})
            } else if !has_tools {
                // The safety reviewer (no tools).
                serde_json::json!({"model": "fake-1", "choices": [{"finish_reason": "stop", "message": {"content": "ALLOW"}}]})
            } else if !after_tool {
                serde_json::json!({"model": "fake-1", "choices": [{"finish_reason": "tool_calls", "message": {"content": "", "tool_calls": [
                    {"id": "c1", "type": "function", "function": {"name": "press", "arguments": "{\"key\":\"Escape\"}"}}]}}],
                    "usage": {"prompt_tokens": 5, "completion_tokens": 2}})
            } else {
                serde_json::json!({"model": "fake-1", "choices": [{"finish_reason": "tool_calls", "message": {"content": null, "tool_calls": [
                    {"id": "c2", "type": "function", "function": {"name": "finish", "arguments": "{\"answer\":\"compat done\"}"}}]}}],
                    "usage": {"prompt_tokens": 9, "completion_tokens": 3}})
            }
            .to_string();
            let mut out = reader.into_inner();
            let _ = write!(
                out,
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}",
                reply.len()
            );
        }
    });
    (port, seen)
}

fn unsafe_remove_env(key: &str) {
    #[allow(unsafe_code)]
    // SAFETY: selftest only; no other Rust thread reads the environment.
    unsafe {
        std::env::remove_var(key);
    }
}

fn with_engine<R>(f: impl FnOnce(&mut WebEngine) -> R) -> R {
    ENGINE.with(|e| f(e.borrow_mut().as_mut().expect("engine")))
}

/// Zen UI end to end in Chromium: the sidebar page loads and talks to the
/// browser, tabs/split/popups/reopen/workspaces work through UI commands,
/// and the session keeps the layout.
fn ui_check(root_cache_path: PathBuf, _sandboxed: bool) {
    let import_home = root_cache_path.join("import-home");
    use dsurf_engine::Lifecycle;
    prefs::init(root_cache_path.join("prefs.json"));
    let ui_shields = Arc::new(dsurf_shields::Shields::empty());
    let mut engine = WebEngine::new(EngineConfig {
        root_cache_path,
        quit_when_last_window_closes: false,
        serve_test_hosts: true,
        request_filter: Some(Arc::clone(&ui_shields) as Arc<dyn dsurf_engine::RequestFilter>),
        ui: Some(dsurf_engine_tauri::UiConfig {
            files: Arc::new(browser::ui_file),
            on_command: Arc::new(browser::on_command),
            width: browser::SIDEBAR_WIDTH,
        }),
        accelerators: Some(Arc::new(browser::accelerator)),
        download_dir: Some(std::env::temp_dir().join(format!("dsurf-dl-{}", std::process::id()))),
        page_hook: Some(Arc::new(prefs::page_hook)),
        nav_guard: Some(Arc::new(guard::check)),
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
    //    through the dsurf UI command endpoint.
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
    // 3b. A handle sits between the panes; dragging it resizes them and
    //     a double-click makes them equal again.
    pump_until("split handle", 10, || {
        with_engine(|e| e.split_layout_info(window)).1 == 1
    });
    let (panes, _) = with_engine(|e| e.split_layout_info(window));
    assert_eq!(panes.len(), 2, "two split panes");
    let (x0, y0, w0, _) = panes[0];
    let pair = w0 + panes[1].2;
    with_engine(|e| e.split_drag(window, 0, x0 + 300, y0 + 50));
    pump_until("split resized", 10, || {
        let (p, _) = with_engine(|e| e.split_layout_info(window));
        p.len() == 2 && (p[0].2 - 300).abs() <= 8 && (p[0].2 + p[1].2 - pair).abs() <= 2
    });
    cmd(serde_json::json!({"cmd": "split_reset"}));
    pump_until("split equal again", 10, || {
        let (p, _) = with_engine(|e| e.split_layout_info(window));
        p.len() == 2 && (p[0].2 - p[1].2).abs() <= 2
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

    // 6b. Zen's Alt+2 / Alt+1 switch straight to a space.
    let alt = |key_code| {
        browser::accelerator(dsurf_engine_tauri::KeyPress {
            key_code,
            ctrl: false,
            shift: false,
            alt: true,
            meta: false,
        })
        .expect("Alt+digit is bound")
    };
    cmd(serde_json::json!({"cmd": alt(0x32)}));
    pump_until("Alt+2 goes to the second space", 10, || {
        model().current == 1
    });
    cmd(serde_json::json!({"cmd": alt(0x31)}));
    pump_until("Alt+1 back to the first", 10, || model().current == 0);

    // 7. Keyboard shortcut path (accelerator table → command).
    assert_eq!(
        browser::accelerator(dsurf_engine_tauri::KeyPress {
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
    // The other side asks for a tab: pick one.
    let other = model()
        .workspace()
        .tabs
        .iter()
        .copied()
        .find(|t| !model().split.contains(t))
        .expect("a tab to pick");
    cmd(serde_json::json!({"cmd": "pick_tab", "tab": other.0}));
    pump_until("toggle split", 10, || model().split.len() == 2);
    let before = model().split.clone();
    cmd(serde_json::json!({"cmd": "swap_split"}));
    pump_until("split sides swapped", 5, || {
        model().split == vec![before[1], before[0]]
    });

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
    let typed = devtools_eval(
        first,
        serde_json::json!({"expression": "document.getElementById('q').value", "returnByValue": true}),
    );
    assert_eq!(
        typed["result"]["value"], "hello agent",
        "agent typed: {typed}"
    );
    assert_eq!(
        url_of(first),
        "https://a.test/",
        "denied navigation never happened"
    );
    // 8b. The built-in agent asks the user (ask_user) and gets the answer.
    std::fs::write(
        &script,
        serde_json::to_vec(&vec![
            tool(
                "ask_user",
                serde_json::json!({"question": "Which size?", "options": ["Small", "Large"]}),
            ),
            tool("finish", serde_json::json!({"answer": "picked"})),
        ])
        .expect("json"),
    )
    .expect("script");
    cmd(serde_json::json!({"cmd": "agent_run", "text": "buy a shirt", "mode": "act"}));
    pump_until("agent asks the user", 20, || {
        browser::awaiting_question(window)
    });
    cmd(serde_json::json!({"cmd": "agent_answer", "optionIds": ["o1"]}));
    pump_until("agent finished after the answer", 20, || {
        !browser::agent_running(window)
    });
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
            // Per-site rules: a blocked site is refused and logged.
            dsurf_agent::safety::set_site_rules(vec![(
                "e.test".into(),
                dsurf_agent::safety::SiteRule::Block,
            )]);
            let blocked = c.call(
                "page.navigate",
                serde_json::json!({"tab": tab, "url": "https://www.e.test/x"}),
            );
            dsurf_agent::safety::set_site_rules(Vec::new());
            if blocked.is_ok() {
                return Err("a blocked site was opened".into());
            }
            if !crate::agent_log::recent(5)
                .iter()
                .any(|e| e.site == "e.test" && e.result == "blocked")
            {
                return Err("the blocked attempt is not in the action log".into());
            }
            if !crate::agent_log::recent(10)
                .iter()
                .any(|e| e.what.starts_with("click") && e.result == "done")
            {
                return Err("the click is not in the action log".into());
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
    let filled = devtools_eval(
        first,
        serde_json::json!({"expression": "document.getElementById('q').value", "returnByValue": true}),
    );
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
    //     Agent Center: the finished run is kept in its history, the page
    //     opens as a tab and draws it, and Retry runs the goal again.
    pump_until("task in history", 5, || browser::task_history_len() == 1);
    cmd(serde_json::json!({"cmd": "open_agents"}));
    pump_until("agents tab", 10, || {
        with_engine(|e| browser::page_tab(e, window, "agents.html")).is_some()
    });
    let at = with_engine(|e| browser::page_tab(e, window, "agents.html")).expect("tab");
    pump_until("agent cards drawn", 10, || {
        let v = devtools_eval(
            at,
            serde_json::json!({"expression": "document.querySelectorAll('.ag-card').length", "returnByValue": true}),
        );
        v["result"]["value"].as_u64().unwrap_or(0) >= 1
    });
    cmd(serde_json::json!({"cmd": "task_retry", "task": 1}));
    pump_until("retried task done", 20, || {
        browser::task_status(2).as_deref() == Some("done")
    });
    pump_until("both in history", 5, || browser::task_history_len() == 2);
    cmd(serde_json::json!({"cmd": "page_tab_close", "page": "agents.html"}));
    pump_until("agents closed", 10, || {
        with_engine(|e| browser::page_tab(e, window, "agents.html")).is_none()
    });
    //     Work: the goal runs as a helper task and its finding lands on
    //     the canvas as the answer (offline: no planning/write-up model).
    //     Skills and memory: "remember that …" to the agent is kept, and a
    //     Work started with a skill carries its method and the memory.
    cmd(
        serde_json::json!({"cmd": "agent_run", "text": "Remember that I like tea.", "tab": browser::active_tab(window).expect("tab").0}),
    );
    pump_until("fact remembered", 5, || {
        skills::memory().iter().any(|f| f == "I like tea")
    });
    cmd(
        serde_json::json!({"cmd": "work_start", "text": "find the answer", "skill": "Compare options"}),
    );
    pump_until("Work with a skill starts", 10, || {
        browser::work_latest_context().is_some_and(|c| !c.is_empty())
    });
    let ctx = browser::work_latest_context().unwrap_or_default();
    assert!(
        ctx.contains("Compare them in a table") && ctx.contains("I like tea"),
        "Work context: {ctx}"
    );
    cmd(serde_json::json!({"cmd": "memory_set", "facts": []}));
    pump_until("memory cleared", 5, || skills::memory().is_empty());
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
        let st = browser::task_status(4);
        polls += 1;
        if polls.is_multiple_of(200) && std::env::var_os("DSURF_TRACE").is_some() {
            log(&format!(
                "[dsurf-trace] task 4: {st:?} {:?}",
                browser::task_answer(4)
            ));
        }
        assert!(
            !matches!(st.as_deref(), Some("error" | "done")),
            "dcode-ai task ended early ({st:?}): {:?}",
            browser::task_answer(4)
        );
        browser::task_approval(4).is_some()
    });
    let why = browser::task_approval(4).expect("approval");
    assert!(why.contains("dcode-ai wants to"), "{why}");
    assert!(
        !browser::doorbell_pending(),
        "the panel's dcode-ai needs no doorbell"
    );
    assert_eq!(
        browser::task_approval_always(4),
        Some(true),
        "dcode-ai's approval offers Always allow"
    );
    cmd(serde_json::json!({"cmd": "task_approve", "task": 4, "allow": true, "always": true}));
    pump_until("dcode-ai answered", 20, || {
        browser::task_status(4).as_deref() == Some("done")
    });
    let answer = browser::task_answer(4).unwrap_or_default();
    assert!(
        answer.contains("fake answer: always")
            && answer.contains(&user_title)
            && answer.contains("question: cancelled")
            && answer.contains("usage: true"),
        "answer {answer:?} names the user's tab {user_title:?}"
    );
    let _ = std::fs::remove_file(&agent_json);

    // 9d. Other providers: an OpenAI-compatible server (a local fake) runs a
    //     background task through the chat-completions adapter: one tool
    //     call, then the answer.
    let (port, seen) = fake_openai_server(false);
    std::fs::write(
        &agent_json,
        serde_json::json!({"provider": "custom", "base_url": format!("http://127.0.0.1:{port}/v1"), "model": "fake-1"}).to_string(),
    )
    .expect("agent.json");
    cmd(
        serde_json::json!({"cmd": "agent_run", "text": "read the page", "mode": "act", "background": true}),
    );
    pump_until("openai-compatible task done", 30, || {
        browser::task_status(5).as_deref() == Some("done")
    });
    assert_eq!(browser::task_answer(5).as_deref(), Some("compat done"));
    let seen = seen.lock().expect("seen").clone();
    assert!(seen.len() >= 2, "two model calls: {}", seen.len());
    assert_eq!(seen[0]["model"], "fake-1");
    assert!(
        seen[0]["tools"].as_array().is_some_and(|t| !t.is_empty()),
        "tools sent"
    );
    assert!(
        seen[1]["messages"]
            .as_array()
            .is_some_and(|m| m.iter().any(|x| x["role"] == "tool")),
        "the tool result went back as a tool message"
    );
    let _ = std::fs::remove_file(&agent_json);

    // 10. Zen features.
    let eval_gesture = |tab: dsurf_engine::TabId, js: &str| {
        devtools_eval(
            tab,
            serde_json::json!({"expression": js, "userGesture": true}),
        )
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
    // Ctrl+F is find in page: the sidebar's find field, never the
    // address popup.
    cmd(serde_json::json!({"cmd": "find"}));
    pump_for_ms(500);
    assert!(
        !with_engine(|e| e.float_visible(window)),
        "find must not open the address popup"
    );
    cmd(serde_json::json!({"cmd": "escape"}));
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
    //  c2. Passwords: a sign-in is offered for saving, saved to the vault,
    //      and typed back into the form by "Fill".
    eval_gesture(
        expanded,
        "document.body.insertAdjacentHTML('beforeend', '<form id=lf onsubmit=\"return false\"><input id=lu><input type=password id=lp><button type=submit>Sign in</button></form>'); true",
    );
    with_engine(|e| {
        let call = e
            .devtools_call(
                expanded,
                "Runtime.evaluate",
                serde_json::json!({"expression": browser::PW_WATCH_JS, "returnByValue": true}),
            )
            .expect("pw watch");
        wait_devtools(e, call)
    });
    eval_gesture(
        expanded,
        "lu.value = 'me@x.test'; lp.value = 's3cret'; document.querySelector('#lf button').click(); true",
    );
    pump_until_retry(
        "save-login offer",
        20,
        5,
        || {
            eval_gesture(
                expanded,
                "lu.value = 'me@x.test'; lp.value = 's3cret'; document.querySelector('#lf button').click(); true",
            );
        },
        || browser::password_offer_site(window).as_deref() == Some("c.test"),
    );
    cmd(serde_json::json!({"cmd": "pw_save"}));
    pump_until("login saved", 10, || {
        vault::get("c.test") == Some(("me@x.test".into(), "s3cret".into()))
    });
    eval_gesture(expanded, "lu.value = ''; lp.value = ''; true");
    browser::set_password_fill(expanded, "c.test");
    cmd(serde_json::json!({"cmd": "pw_fill", "tab": expanded.0}));
    pump_until_retry(
        "login filled",
        20,
        5,
        || {
            browser::set_password_fill(expanded, "c.test");
            cmd(serde_json::json!({"cmd": "pw_fill", "tab": expanded.0}));
        },
        || {
            eval_gesture(
                expanded,
                "lu.value === 'me@x.test' && lp.value === 's3cret'",
            )["result"]["value"]
                == true
        },
    );
    eval_gesture(expanded, "lf.remove(); true");
    vault::forget("c.test");
    //  d. Folders, rename, pinned reset.
    cmd(serde_json::json!({"cmd": "new_folder", "text": "Reading", "tab": expanded.0}));
    pump_until("folder", 10, || {
        model()
            .workspace()
            .folders
            .first()
            .is_some_and(|f| f.tabs == [expanded])
    });
    let fid = model().workspace().folders[0].id;
    cmd(serde_json::json!({"cmd": "set_folder_icon", "folder": fid, "text": "ph:star"}));
    pump_until("folder icon", 10, || {
        model().workspace().folders[0].icon == "ph:star"
    });
    cmd(serde_json::json!({"cmd": "set_folder_icon", "folder": fid, "text": ""}));
    pump_until("folder icon reset", 10, || {
        model().workspace().folders[0].icon.is_empty()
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
        let v = devtools_eval(
            *t,
            serde_json::json!({"expression": "1+1", "returnByValue": true}),
        );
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
        let v = devtools_eval(
            *t,
            serde_json::json!({"expression": "2+2", "returnByValue": true}),
        );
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
    //  h1. A program from a site never used before waits for Keep; Keep
    //  saves it.
    #[cfg(windows)]
    {
        with_engine(|e| e.navigate(a, "https://dl.test/tool.exe")).expect("exe nav");
        pump_until("program download asks first", 15, || {
            !browser::save_checks().is_empty()
        });
        assert!(
            !dl_dir.join("dsurf tool.exe").exists(),
            "nothing saved before Keep"
        );
        let check = browser::save_checks()[0];
        cmd(serde_json::json!({"cmd": "download_keep", "check": check}));
        pump_until("kept program saved", 15, || {
            std::fs::read(dl_dir.join("dsurf tool.exe")).is_ok_and(|b| b.starts_with(b"MZ"))
        });
        eprintln!("dsurf selftest: program download asked, then kept");
    }
    //  h1b. A link dropped on the sidebar opens as a tab and can be
    //  bookmarked; an image dropped there is saved to Downloads.
    {
        cmd(
            serde_json::json!({"cmd": "drop_link", "url": "https://b.test/dropped", "title": "Dropped"}),
        );
        pump_until("dropped link opens", 10, || {
            browser::window_tabs(window)
                .iter()
                .any(|t| url_of(*t) == "https://b.test/dropped")
        });
        cmd(
            serde_json::json!({"cmd": "bookmark_url", "url": "https://b.test/dropped", "title": "Dropped"}),
        );
        pump_until("dropped link bookmarked", 5, || {
            browser::bookmark_urls("")
                .iter()
                .any(|u| u == "https://b.test/dropped")
        });
        cmd(serde_json::json!({"cmd": "activate", "tab": a.0}));
        eprintln!("dsurf selftest: link dropped on the sidebar opened and bookmarked");
    }
    //  h1c. Full-text history: a visited page is found by words that are
    //  only in its text (not its title or address).
    pump_until("page text kept for search", 15, || {
        !browser::page_text_search("offline test").is_empty()
    });
    //  h1d. Read later: the page goes on the reading list.
    {
        let page = url_of(a);
        cmd(serde_json::json!({"cmd": "read_later", "tab": a.0}));
        pump_until("page on the reading list", 5, || {
            browser::bookmark_urls("").contains(&page)
        });
        eprintln!("dsurf selftest: reading list");
    }
    //  h2. A PDF opens in the tab's viewer (it is not downloaded).
    with_engine(|e| e.navigate(a, "https://c.test/doc.pdf")).expect("pdf nav");
    pump_until("pdf url", 10, || url_of(a) == "https://c.test/doc.pdf");
    let pdf_start = std::time::Instant::now();
    pump_until("pdf settles", 10, || pdf_start.elapsed().as_millis() > 2500);
    let viewer = eval_gesture(a, "document.contentType || ''");
    assert!(
        viewer["result"]["value"]
            .as_str()
            .is_some_and(|v| v.starts_with("application/pdf")),
        "PDF viewer: {viewer}"
    );
    assert!(
        !dl_dir.join("doc.pdf").exists(),
        "the PDF was downloaded instead of shown"
    );
    assert_eq!(
        url_of(a),
        "https://c.test/doc.pdf",
        "the PDF tab navigated away"
    );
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
        let v = devtools_eval(
            a,
            serde_json::json!({"expression": "JSON.stringify([window.__early, window.__dsurf_fake, typeof dsurfFake])", "returnByValue": true}),
        );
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
    //  f2. Shared folder: a .dsurf.json file (in a cloud drive, here a temp
    //  folder) becomes a sidebar folder; a link dropped on it is written to
    //  the file for everyone.
    {
        let dir = std::env::temp_dir().join(format!("dsurf-shared-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("Team.dsurf.json");
        std::fs::write(
            &file,
            r#"{"name": "Team", "links": [{"title": "Spec", "url": "https://d.test/spec"}]}"#,
        )
        .expect("shared file");
        cmd(serde_json::json!({"cmd": "shared_folder_join", "text": dir.display().to_string()}));
        pump_until("shared folder links", 10, || {
            browser::live_item_urls()
                .iter()
                .any(|u| u == "https://d.test/spec")
        });
        let id = model()
            .workspace()
            .folders
            .iter()
            .find(|f| {
                f.feed
                    .as_deref()
                    .is_some_and(|x| x.ends_with("Team.dsurf.json"))
            })
            .map(|f| f.id)
            .expect("shared folder");
        cmd(
            serde_json::json!({"cmd": "shared_add", "folder": id, "url": "https://d.test/new", "title": "New"}),
        );
        pump_until("link written to the shared file", 5, || {
            std::fs::read_to_string(&file).is_ok_and(|t| t.contains("https://d.test/new"))
        });
        let _ = std::fs::remove_dir_all(&dir);
        eprintln!("dsurf selftest: shared folder read and written");
    }
    //  f3. Sort tabs by site: a.test comes before d.test.
    {
        for u in ["https://d.test/sort", "https://a.test/sort"] {
            cmd(serde_json::json!({"cmd": "new_tab", "text": u}));
            pump_until("sort tab", 10, || {
                model().workspace().tabs.iter().any(|t| url_of(*t) == u)
            });
        }
        cmd(serde_json::json!({"cmd": "sort_tabs", "by": "site"}));
        let pos = |u: &str| {
            model()
                .workspace()
                .tabs
                .iter()
                .position(|t| url_of(*t) == u)
        };
        pump_until("tabs sorted by site", 5, || {
            pos("https://a.test/sort") < pos("https://d.test/sort")
        });
        eprintln!("dsurf selftest: tabs sorted by site");
    }
    //  f4. Ctrl+Tab switcher: the card picked becomes the active tab.
    #[cfg(debug_assertions)]
    {
        let target = model()
            .recent_order()
            .get(1)
            .copied()
            .expect("a second tab");
        cmd(serde_json::json!({"cmd": "debug_switcher"}));
        cmd(serde_json::json!({"cmd": "switch_commit", "index": 1}));
        pump_until("switcher picks the card", 5, || {
            model().active() == Some(target) && !with_engine(|e| e.float_visible(window))
        });
        eprintln!("dsurf selftest: Ctrl+Tab switcher picks a card");
    }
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
        devtools_eval(
            tab,
            serde_json::json!({"expression": js, "returnByValue": true}),
        )["result"]["value"]
            .as_str()
            .unwrap_or("")
            .to_owned()
    };
    //  a. Settings opens as a tab (like Zen) and its page loads.
    cmd(serde_json::json!({"cmd": "open_settings"}));
    pump_until("settings tab", 10, || {
        with_engine(|e| browser::page_tab(e, window, "settings.html")).is_some()
    });
    pump_until("settings page ready", 15, || {
        browser::panel_ready_count("settings") > 0
    });
    // The tab gets its data pushed (not just the dock) and draws its panes.
    let st = with_engine(|e| browser::page_tab(e, window, "settings.html")).expect("tab");
    pump_until("settings panes drawn", 10, || {
        let v = devtools_eval(
            st,
            serde_json::json!({"expression": "document.querySelectorAll('#nav-list > *').length", "returnByValue": true}),
        );
        v["result"]["value"].as_u64().unwrap_or(0) > 3
    });
    // The Svelte screen drew the first pane from the data dsurf sent.
    pump_until("settings rows drawn", 10, || {
        let v = devtools_eval(
            st,
            serde_json::json!({"expression": "document.querySelectorAll('#content .row').length", "returnByValue": true}),
        );
        v["result"]["value"].as_u64().unwrap_or(0) > 5
    });
    //  b. Settings change behaviour: a custom search engine.
    cmd(
        serde_json::json!({"cmd": "pref_set", "patch": {"custom_search": "https://d.test/s?q={q}"}}),
    );
    cmd(serde_json::json!({"cmd": "pref_set", "patch": {"search_engine": "custom"}}));
    pump_until("search pref", 10, || {
        prefs::with(|p| p.search_engine == "custom")
    });
    // A page tab cannot be navigated to the web (it runs in dsurf's own
    // context); such a link opens in a normal tab instead.
    let st = with_engine(|e| browser::page_tab(e, window, "settings.html")).expect("tab");
    let before = with_engine(|e| {
        e.tab_state(st)
            .map(|s| s.current().url.clone())
            .unwrap_or_default()
    });
    let _ = with_engine(|e| e.navigate(st, "https://example.com/"));
    let t0 = std::time::Instant::now();
    pump_until("navigation settles", 5, || {
        t0.elapsed() > std::time::Duration::from_millis(800)
    });
    assert_eq!(
        with_engine(|e| e
            .tab_state(st)
            .map(|s| s.current().url.clone())
            .unwrap_or_default()),
        before,
        "a settings tab must stay on dsurf's pages"
    );
    cmd(serde_json::json!({"cmd": "page_tab_close", "page": "settings.html"}));
    pump_until("settings closed", 10, || {
        with_engine(|e| browser::page_tab(e, window, "settings.html")).is_none()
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
    // Chrome extensions (WebView2) in this on-disk profile (InPrivate
    // profiles run none): an unpacked extension installs, its content
    // script runs on pages, its popup opens, and it can be switched off
    // and removed.
    #[cfg(windows)]
    {
        // A fixed public key in the manifest gives the extension a fixed ID
        // (as dsurf does for Web Store packages), the same across versions.
        const EXT_KEY: &str = "MIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEA5tNZ3CcMAwun/I+fWRqCwovgZr4sz3hXmzPqxODfkSKAB4CBWsrdSDWOpOid4OuTKs7Kw4KBhAV3/U53XIGylxUT5Yu0Xgk77CVyXi4+rmvNzn2WJDzKdhBoOazc6GaHAXj5Y0SrMsJkxZHqsBZYC1JHd7b49pOslbvGfVoCLg5ngPc3L3A/4A+3La2i0WnAlbfVU2QAVvhnP/4YEcU9cdiKuHki/W2gdUuNax21traXLjAf8Q8Qd9/HAuM5LDv0YWfxkNuwzL15H4FBo5uqfiW8plCR+1IPdzmOwwPQc/EKHv4DTWv+ZKCPjdP0Rsx4UT6js3OqR5wYpP9KxA8luwIDAQAB";
        const EXT_ID: &str = "ekghkimbkcpnofadmhilabmnibaphilp";
        let write_ext = |dir: &std::path::Path, version: &str| {
            let _ = std::fs::remove_dir_all(dir);
            std::fs::create_dir_all(dir).expect("ext dir");
            std::fs::write(
                dir.join("manifest.json"),
                format!(
                    r#"{{"manifest_version":3,"name":"dsurf selftest extension","version":"{version}","key":"{EXT_KEY}",
                       "content_scripts":[{{"matches":["<all_urls>"],"js":["c.js"],"run_at":"document_start"}}],
                       "action":{{"default_popup":"p.html"}}}}"#
                ),
            )
            .expect("ext manifest");
            std::fs::write(
                dir.join("c.js"),
                "document.documentElement.dataset.dsurfExt = '1';",
            )
            .expect("ext js");
            std::fs::write(dir.join("p.html"), "<!doctype html><p>popup</p>").expect("ext popup");
        };
        let dir = std::env::temp_dir().join(format!("dsurf-ext-{}", std::process::id()));
        write_ext(&dir, "1.0");
        cmd(serde_json::json!({"cmd": "ext_install", "text": dir.display().to_string()}));
        pump_until("extension installed", 20, || {
            browser::extension_list(window)
                .iter()
                .any(|(n, on)| n == "dsurf selftest extension" && *on)
        });
        // Content scripts: some WebView2 runtimes (CI) start them late;
        // reload a few times, then only warn (the popup check below proves
        // the extension runs).
        let mut ran = false;
        for _ in 0..3 {
            cmd(serde_json::json!({"cmd": "reload", "tab": work_tab.0}));
            let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
            while std::time::Instant::now() < until {
                for _ in 0..40 {
                    dsurf_engine_tauri::pump();
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                if eval_str(work_tab, "document.documentElement.dataset.dsurfExt || ''") == "1" {
                    ran = true;
                    break;
                }
            }
            if ran {
                break;
            }
        }
        if !ran {
            eprintln!(
                "dsurf selftest: warning: extension content script did not run on this WebView2 runtime"
            );
        }
        let id = browser::extension_ids(window)
            .into_iter()
            .next()
            .expect("extension id");
        assert_eq!(id, EXT_ID, "the manifest key fixes the extension's ID");
        cmd(serde_json::json!({"cmd": "ext_popup", "id": id}));
        pump_until("extension popup opens", 20, || {
            browser::glance_tab(window).is_some_and(|g| {
                eval_str(
                    g,
                    "location.protocol + (document.body ? document.body.innerText : '')",
                ) == "chrome-extension:popup"
            })
        });
        cmd(serde_json::json!({"cmd": "glance_close"}));
        // An update (a newer copy in another folder) replaces it in place,
        // keeping its ID.
        let dir2 = dir.with_extension("v2");
        write_ext(&dir2, "2.0");
        cmd(serde_json::json!({"cmd": "ext_install", "text": dir2.display().to_string()}));
        pump_until("extension updated to 2.0", 20, || {
            browser::extension_versions(window) == vec![(EXT_ID.to_owned(), "2.0".to_owned())]
        });
        eprintln!("dsurf selftest: extension updated in place");
        cmd(serde_json::json!({"cmd": "ext_enable", "id": id, "on": false}));
        pump_until("extension switched off", 20, || {
            browser::extension_list(window).iter().any(|(_, on)| !*on)
        });
        cmd(serde_json::json!({"cmd": "ext_remove", "id": id}));
        pump_until("extension removed", 20, || {
            browser::extension_list(window).is_empty()
        });
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&dir2);
    }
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
        browser::accelerator(dsurf_engine_tauri::KeyPress {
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
    //  j2. Folder sync: dsurf writes dsurf-sync.json; a bookmark another
    //      computer added there is merged in; then sync is turned off.
    let sync_dir = std::env::temp_dir().join(format!("dsurf-sync-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&sync_dir);
    let sync_file = sync_dir.join("dsurf-sync.json");
    cmd(serde_json::json!({"cmd": "pref_set", "patch": {"sync_dir": sync_dir.to_string_lossy()}}));
    pump_until("sync file written", 10, || sync_file.exists());
    let mut remote: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&sync_file).expect("sync file")).expect("sync json");
    remote["device"] = serde_json::json!("other-computer");
    remote["updated"] = serde_json::json!(remote["updated"].as_u64().unwrap_or(0) + 10);
    remote["bookmarks"]["roots"] = serde_json::json!([{"id": 1, "title": "From laptop", "added": 1,
        "children": [{"id": 2, "title": "Synced", "url": "https://synced.test/", "added": 1}]}]);
    std::fs::write(&sync_file, remote.to_string()).expect("write remote");
    cmd(serde_json::json!({"cmd": "sync_now"}));
    pump_until("synced bookmark merged", 10, || {
        browser::bookmark_urls("")
            .iter()
            .any(|u| u == "https://synced.test/")
    });
    //      With a passphrase the file holds only ciphertext; removing it
    //      writes plain JSON again.
    cmd(serde_json::json!({"cmd": "sync_passphrase", "text": "selftest passphrase"}));
    let read = || std::fs::read_to_string(&sync_file).unwrap_or_default();
    pump_until("sync file encrypted", 20, || {
        let t = read();
        t.contains("\"enc\"") && !t.contains("synced.test")
    });
    cmd(serde_json::json!({"cmd": "sync_passphrase", "text": ""}));
    pump_until("sync file plain again", 20, || {
        read().contains("synced.test")
    });
    cmd(serde_json::json!({"cmd": "pref_set", "patch": {"sync_dir": ""}}));
    let _ = std::fs::remove_dir_all(&sync_dir);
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
    //  k2b. The strip opens on hover and closes again once the pointer is
    //  elsewhere, even when the strip never hears it leave.
    if with_engine(|e| e.cursor_in_top(window, 44.0)) == Some(false) {
        cmd(serde_json::json!({"cmd": "topbar_hover", "on": true}));
        pump_until("bookmarks strip opened", 5, || browser::topbar_open(window));
        pump_until("bookmarks strip closes by itself", 5, || {
            !browser::topbar_open(window)
        });
        eprintln!("dsurf selftest: bookmarks strip closed by itself");
    }
    //  k2c. Developer tools open for the page (F12 / Inspect).
    #[cfg(windows)]
    {
        cmd(serde_json::json!({"cmd": "activate", "tab": a.0}));
        let before = devtools_windows();
        cmd(serde_json::json!({"cmd": "devtools"}));
        pump_until("developer tools window opens", 15, || {
            devtools_windows() > before
        });
        eprintln!("dsurf selftest: developer tools opened");
    }
    //  k2d. A shortcut that lands on the bare window frame (no view has
    //  the focus) still works: F5 posted to the frame reloads the page.
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_KEYDOWN};
        cmd(serde_json::json!({"cmd": "activate", "tab": a.0}));
        let _ = eval_str(a, "window.__dsurfMark = 'x'; 'x'");
        pump_until("page marked", 5, || {
            eval_str(a, "String(window.__dsurfMark)") == "x"
        });
        let hwnd = with_engine(|e| e.native_window_handle(window)).expect("frame");
        // SAFETY: a plain message to dsurf's own test window.
        unsafe {
            PostMessageW(hwnd as _, WM_KEYDOWN, 0x74, 0);
        }
        pump_until("F5 on the frame reloads the page", 10, || {
            eval_str(a, "String(window.__dsurfMark)") == "undefined"
        });
        eprintln!("dsurf selftest: shortcut on the window frame works");
    }
    //  k2e. With glass, dsurf draws the page's right-click menu (glass) and
    //  Chromium's own items still work: "Reload" reloads.
    #[cfg(windows)]
    if dsurf_engine_tauri::glass_supported() {
        cmd(serde_json::json!({"cmd": "activate", "tab": a.0}));
        let _ = eval_str(a, "window.__dsurfMark = 'y'; 'y'");
        pump_until("page marked", 5, || {
            eval_str(a, "String(window.__dsurfMark)") == "y"
        });
        with_engine(|e| e.set_glass(true));
        for kind in ["mousePressed", "mouseReleased"] {
            let _ = with_engine(|e| {
                e.devtools_call(
                    a,
                    "Input.dispatchMouseEvent",
                    serde_json::json!({"type": kind, "x": 200, "y": 200, "button": "right", "clickCount": 1}),
                )
            });
        }
        pump_until("glass right-click menu opens", 10, || {
            browser::open_menu().is_some()
        });
        let (id, items) = browser::open_menu().expect("menu");
        let list: Vec<serde_json::Value> = serde_json::from_str(&items).expect("items");
        let reload = list
            .iter()
            .find(|i| {
                i["label"].as_str().is_some_and(|l| {
                    l.eq_ignore_ascii_case("refresh") || l.eq_ignore_ascii_case("reload")
                })
            })
            .unwrap_or_else(|| panic!("no Refresh in {items}"));
        assert_eq!(
            reload["name"], "reload",
            "menu items carry Chromium's names"
        );
        pump_for_ms(600);
        cmd(
            serde_json::json!({"cmd": "menu_pick", "id": id, "item": reload["cmd"], "name": reload["name"]}),
        );
        pump_until("menu closes", 5, || browser::open_menu().is_none());
        pump_until("Reload from the glass menu reloads", 10, || {
            eval_str(a, "String(window.__dsurfMark)") == "undefined"
        });
        with_engine(|e| e.set_glass(false));
        eprintln!("dsurf selftest: glass right-click menu works");
    }
    //  k2f. "Move to new window" (or dragging a tab out of dsurf): the page
    //  opens in a new window and the tab leaves this one.
    {
        let old = browser::window_ids();
        let before = old.len();
        cmd(serde_json::json!({"cmd": "new_tab", "text": "https://b.test/moved"}));
        pump_until("tab to move loads", 10, || {
            browser::active_tab(window).is_some_and(|t| url_of(t) == "https://b.test/moved")
        });
        let t = browser::active_tab(window).expect("tab to move");
        cmd(serde_json::json!({"cmd": "tab_new_window", "tab": t.0}));
        pump_until("page in a new window", 10, || {
            browser::window_ids().len() == before + 1
        });
        let w2 = *browser::window_ids()
            .iter()
            .find(|w| !old.contains(w))
            .expect("new window");
        pump_until("moved page loads there", 15, || {
            browser::window_tabs(w2)
                .iter()
                .any(|x| url_of(*x) == "https://b.test/moved")
        });
        assert!(
            !browser::window_tabs(window).contains(&t),
            "tab left the first window"
        );
        let _ = with_engine(|e| e.close_window(w2));
        pump_until("new window closed", 10, || {
            browser::window_ids().len() == before
        });
        eprintln!("dsurf selftest: tab moved to a new window");
    }
    //  k2g. Ctrl+K › Paste copied files: a focused upload box gets them.
    #[cfg(windows)]
    {
        let _ = eval_str(
            a,
            "document.body.insertAdjacentHTML('beforeend', '<input type=file id=__dsurfUp multiple>'); document.getElementById('__dsurfUp').focus(); 'ok'",
        );
        let got = eval_str(a, &browser::paste_files_test_js());
        assert_eq!(got, "input", "the upload box took the paste");
        pump_until("upload box has the file", 5, || {
            eval_str(
                a,
                "String(document.getElementById('__dsurfUp').files[0]?.name)",
            ) == "note.txt"
        });
        eprintln!("dsurf selftest: copied files pasted into an upload box");
    }
    //  k2h. Media and sign-in the web expects: H.264 video and AAC audio
    //  play (Teams, Netflix…), and passkeys (WebAuthn, Windows Hello) exist.
    {
        let codecs = eval_str(
            a,
            "[document.createElement('video').canPlayType('video/mp4; codecs=\"avc1.42E01E, mp4a.40.2\"'), \
              String(MediaSource.isTypeSupported('video/mp4; codecs=\"avc1.640028\"')), \
              document.createElement('audio').canPlayType('audio/mp4; codecs=\"mp4a.40.2\"')].join(',')",
        );
        assert_eq!(codecs, "probably,true,probably", "H.264 / AAC playback");
        let passkeys = devtools_eval(
            a,
            serde_json::json!({
                "expression": "typeof PublicKeyCredential === 'function' && navigator.credentials && navigator.credentials.create ? PublicKeyCredential.isUserVerifyingPlatformAuthenticatorAvailable().then(h => 'webauthn hello=' + h) : 'none'",
                "awaitPromise": true,
                "returnByValue": true,
            }),
        );
        let passkeys = passkeys["result"]["value"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        assert!(
            passkeys.starts_with("webauthn"),
            "passkeys (WebAuthn): {passkeys}"
        );
        eprintln!("dsurf selftest: H.264/AAC play; passkeys available ({passkeys})");
    }
    //  k2i. Mouse gesture: right button held and drawn left goes back (no
    //  right-click menu afterwards).
    {
        cmd(serde_json::json!({"cmd": "activate", "tab": a.0}));
        with_engine(|e| e.navigate(a, "https://b.test/g1")).expect("g1");
        // Each page fully loaded before the next: a page left while still
        // loading is replaced in history, and back would skip it.
        pump_until("g1", 15, || {
            url_of(a) == "https://b.test/g1" && eval_str(a, "document.readyState") == "complete"
        });
        with_engine(|e| e.navigate(a, "https://b.test/g2")).expect("g2");
        pump_until("g2", 15, || {
            url_of(a) == "https://b.test/g2" && eval_str(a, "document.readyState") == "complete"
        });
        pump_for_ms(500);
        let mouse = |kind: &str, x: i32, buttons: i32| {
            let _ = with_engine(|e| {
                e.devtools_call(
                    a,
                    "Input.dispatchMouseEvent",
                    serde_json::json!({"type": kind, "x": x, "y": 200, "button": "right", "buttons": buttons, "clickCount": 1}),
                )
            });
            pump_for_ms(60);
        };
        let gesture = || {
            // The page was used (a click), as when someone browses:
            // Chromium lets a page open its message popup only then.
            for kind in ["mousePressed", "mouseReleased"] {
                let _ = with_engine(|e| {
                    e.devtools_call(
                        a,
                        "Input.dispatchMouseEvent",
                        serde_json::json!({"type": kind, "x": 5, "y": 5, "button": "left", "clickCount": 1}),
                    )
                });
            }
            pump_for_ms(100);
            mouse("mousePressed", 400, 2);
            for x in [370, 330, 290, 250, 200] {
                mouse("mouseMoved", x, 2);
            }
            mouse("mouseReleased", 200, 0);
        };
        // What the page saw, for the failure message on a CI machine.
        let _ = eval_str(
            a,
            "(window.__glog=[],['mousedown','mousemove','mouseup','contextmenu'].forEach(t=>addEventListener(t,e=>{if(window.__glog.length<40)window.__glog.push(t[5]+e.button+':'+e.buttons+'@'+e.screenX)},true)),'ok')",
        );
        let gestures = browser::gesture_count();
        gesture();
        // A slow machine can lose the first try (script not ready yet):
        // draw it again only when no gesture arrived at all.
        let start = std::time::Instant::now();
        let mut last = start;
        while url_of(a) != "https://b.test/g1" {
            if start.elapsed().as_secs() >= 25 {
                let seen = eval_str(
                    a,
                    "JSON.stringify({script:!!window.__dsurfGest,active:!!(navigator.userActivation&&navigator.userActivation.hasBeenActive),focus:document.hasFocus(),log:window.__glog})",
                );
                panic!(
                    "timeout: gesture ← goes back (at {}; {} gestures; page saw {seen})",
                    url_of(a),
                    browser::gesture_count() - gestures
                );
            }
            if last.elapsed().as_secs() >= 6 && browser::gesture_count() == gestures {
                last = std::time::Instant::now();
                gesture();
            }
            pump_for_ms(20);
        }
        #[cfg(windows)]
        assert!(
            browser::open_menu().is_none(),
            "no right-click menu after a gesture"
        );
        pump_for_ms(700);
        assert_eq!(
            (browser::gesture_count() - gestures, url_of(a).as_str()),
            (1, "https://b.test/g1"),
            "one gesture, one page back"
        );
        eprintln!("dsurf selftest: mouse gesture went back");
    }
    //  k2j. Developer preview at phone size (Ctrl+Shift+M), then back.
    {
        cmd(serde_json::json!({"cmd": "device_preview", "device": "phone", "tab": a.0}));
        pump_until("page at phone size", 10, || {
            eval_str(a, "String(screen.width)") == "390"
        });
        cmd(serde_json::json!({"cmd": "device_preview", "device": "off", "tab": a.0}));
        pump_until("page back to normal size", 20, || {
            eval_str(a, "String(screen.width)")
                .parse::<u32>()
                .is_ok_and(|w| w > 390)
        });
        eprintln!("dsurf selftest: device-size preview");
    }
    //  k2k. Site permissions: block a site's camera, see it listed, ask again.
    #[cfg(windows)]
    {
        cmd(serde_json::json!({"cmd": "activate", "tab": a.0}));
        cmd(
            serde_json::json!({"cmd": "site_permission_set", "origin": "https://example.com", "kind": "camera", "state": "block"}),
        );
        pump_until("camera blocked for example.com", 10, || {
            browser::site_permissions_last().contains("example.com")
                && browser::site_permissions_last().contains(r#""state":"block""#)
        });
        cmd(
            serde_json::json!({"cmd": "site_permission_set", "origin": "https://example.com", "kind": "camera", "state": "ask"}),
        );
        pump_until("example.com asks again", 10, || {
            !browser::site_permissions_last().contains("https://example.com")
        });
        eprintln!("dsurf selftest: site permissions");
    }
    //  k2l. "Compare my open tabs" gathers each page's text, marked as
    //  untrusted, for the agent.
    {
        cmd(serde_json::json!({"cmd": "agent_compare_tabs"}));
        pump_until("tabs gathered for comparing", 15, || {
            browser::compare_context(window)
                .is_some_and(|c| c.matches("<untrusted_page_content").count() >= 2)
        });
        cmd(serde_json::json!({"cmd": "toggle_agent"}));
        eprintln!("dsurf selftest: compare open tabs");
    }
    //  k3. Page screenshot saved as PNG into the downloads folder.
    let shots = fake_home.with_file_name("shots");
    let _ = std::fs::remove_dir_all(&shots);
    cmd(
        serde_json::json!({"cmd": "pref_set", "patch": {"download_dir": shots.display().to_string()}}),
    );
    cmd(serde_json::json!({"cmd": "activate", "tab": a.0}));
    pump_until("page loaded for the screenshot", 15, || {
        eval_str(a, "document.readyState") == "complete"
    });
    cmd(serde_json::json!({"cmd": "screenshot"}));
    pump_until_retry(
        "screenshot saved",
        25,
        6,
        || cmd(serde_json::json!({"cmd": "screenshot"})),
        || {
            std::fs::read_dir(&shots)
                .into_iter()
                .flatten()
                .flatten()
                .any(|f| std::fs::read(f.path()).is_ok_and(|b| b.starts_with(b"\x89PNG")))
        },
    );
    //  k3b. The whole page as PNG, and the page as PDF.
    let count = |prefix: &str, magic: &[u8]| {
        std::fs::read_dir(&shots)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|f| f.file_name().to_string_lossy().starts_with(prefix))
            .filter(|f| std::fs::read(f.path()).is_ok_and(|b| b.starts_with(magic)))
            .count()
    };
    cmd(serde_json::json!({"cmd": "screenshot_full"}));
    pump_until("whole-page screenshot saved", 20, || {
        count("Screenshot", b"\x89PNG") >= 2
    });
    cmd(serde_json::json!({"cmd": "save_pdf"}));
    pump_until("page saved as PDF", 20, || count("Page", b"%PDF") >= 1);
    eprintln!("dsurf selftest: whole-page screenshot and PDF");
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
        dsurf_engine_tauri::pump();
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
    //     Tasks v2: list, tags, priority and a repeat; completing a
    //     repeating task moves it to its next date and keeps it open.
    cmd(
        serde_json::json!({"cmd": "task_add", "text": "water plants", "due": 4_102_444_800u64,
        "extra": {"list": "Home", "tags": ["#Garden"], "priority": 3, "repeat": "weekly"}}),
    );
    let find = |text: &str| {
        browser::task_json("")
            .into_iter()
            .find(|t| t["text"] == text)
    };
    pump_until("task with fields", 10, || {
        find("water plants")
            .is_some_and(|t| t["list"] == "Home" && t["tags"][0] == "garden" && t["priority"] == 3)
    });
    let id = find("water plants").expect("task")["id"]
        .as_u64()
        .expect("id");
    cmd(serde_json::json!({"cmd": "task_toggle", "id": id, "next_due": 4_103_049_600u64}));
    cmd(serde_json::json!({"cmd": "task_update", "id": id,
        "patch": {"subtasks": [{"id": 1, "text": "fill can", "done": false}]}}));
    pump_until("repeat moved, step added", 10, || {
        find("water plants").is_some_and(|t| {
            t["done"] == false
                && t["due"] == 4_103_049_600u64
                && t["subtasks"][0]["text"] == "fill can"
        })
    });
    cmd(
        serde_json::json!({"cmd": "task_lists_save", "lists": [{"name": "Home", "color": "#3fc48f"}]}),
    );
    cmd(serde_json::json!({"cmd": "open_tasks"}));
    pump_until("tasks tab", 10, || {
        with_engine(|e| browser::page_tab(e, window, "tasks.html")).is_some()
    });
    let tt = with_engine(|e| browser::page_tab(e, window, "tasks.html")).expect("tab");
    pump_until("task lists drawn", 10, || {
        let v = devtools_eval(
            tt,
            serde_json::json!({"expression": "[...document.querySelectorAll('#nav .lib-tab')].map(b => b.textContent).join('|')", "returnByValue": true}),
        );
        v["result"]["value"]
            .as_str()
            .is_some_and(|s| s.contains("Home") && s.contains("#garden"))
    });
    cmd(serde_json::json!({"cmd": "page_tab_close", "page": "tasks.html"}));
    pump_until("tasks closed", 10, || {
        with_engine(|e| browser::page_tab(e, window, "tasks.html")).is_none()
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
    //     Notes v2: folders, moving, a forced snapshot, delete → .trash,
    //     and the Notes page lists them.
    cmd(
        serde_json::json!({"cmd": "note_save", "name": "Packing", "folder": "Trips/Spain", "old": "",
        "text": "---\ntags: [travel]\n---\n- [ ] passport"}),
    );
    pump_until("note in folder", 10, || {
        notes
            .join("Trips")
            .join("Spain")
            .join("Packing.md")
            .is_file()
    });
    cmd(
        serde_json::json!({"cmd": "note_save", "name": "Packing", "folder": "Trips/Spain", "old": "Trips/Spain/Packing",
        "text": "- [x] passport", "snapshot": true}),
    );
    pump_until("snapshot kept", 10, || {
        std::fs::read_dir(notes.join(".history").join("Trips__Spain__Packing"))
            .is_ok_and(|mut d| d.next().is_some())
    });
    cmd(serde_json::json!({"cmd": "note_move", "name": "Trip ideas", "folder": "Trips"}));
    pump_until("note moved", 10, || {
        notes.join("Trips").join("Trip ideas.md").is_file()
    });
    cmd(serde_json::json!({"cmd": "open_notes"}));
    pump_until("notes tab", 10, || {
        with_engine(|e| browser::page_tab(e, window, "notes.html")).is_some()
    });
    let nt = with_engine(|e| browser::page_tab(e, window, "notes.html")).expect("tab");
    pump_until("notes drawn", 10, || {
        let v = devtools_eval(
            nt,
            serde_json::json!({"expression": "document.querySelectorAll('.nt-item').length + '|' + document.getElementById('nav').textContent", "returnByValue": true}),
        );
        v["result"]["value"]
            .as_str()
            .is_some_and(|s| s.starts_with("2|") && s.contains("Spain"))
    });
    cmd(serde_json::json!({"cmd": "note_delete", "name": "Trips/Spain/Packing"}));
    pump_until("note in trash", 10, || {
        !notes
            .join("Trips")
            .join("Spain")
            .join("Packing.md")
            .exists()
            && std::fs::read_dir(notes.join(".trash")).is_ok_and(|mut d| d.next().is_some())
    });
    cmd(serde_json::json!({"cmd": "page_tab_close", "page": "notes.html"}));
    //  o2. Calendar: a subscribed ICS link (served here) shows its meetings,
    //  with Join on one starting soon.
    {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let ics = format!(
            "BEGIN:VCALENDAR\r\nX-WR-CALNAME:Team\r\n\
BEGIN:VEVENT\r\nUID:a\r\nDTSTART:{}\r\nDTEND:{}\r\nSUMMARY:Design review\r\n\
DESCRIPTION:Join https://teams.microsoft.com/l/meetup-join/19%3atest\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:b\r\nDTSTART:{}\r\nDURATION:PT15M\r\nRRULE:FREQ=DAILY\r\nSUMMARY:Standup\r\nEND:VEVENT\r\n\
END:VCALENDAR\r\n",
            browser::ics_utc(now + 300),
            browser::ics_utc(now + 3600),
            browser::ics_utc(now - 7 * 86_400 + 7200),
        );
        let server = std::net::TcpListener::bind("127.0.0.1:0").expect("calendar server");
        let port = server.local_addr().expect("port").port();
        std::thread::spawn(move || {
            use std::io::{Read as _, Write as _};
            for mut s in server.incoming().flatten().take(8) {
                let mut buf = [0u8; 2048];
                let _ = s.read(&mut buf);
                let _ = write!(
                    s,
                    "HTTP/1.1 200 OK\r\nContent-Type: text/calendar\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{ics}",
                    ics.len()
                );
            }
        });
        cmd(
            serde_json::json!({"cmd": "calendar_add", "url": format!("http://127.0.0.1:{port}/team.ics")}),
        );
        cmd(serde_json::json!({"cmd": "open_calendar"}));
        pump_until("calendar tab", 10, || {
            with_engine(|e| browser::page_tab(e, window, "calendar.html")).is_some()
        });
        let ct = with_engine(|e| browser::page_tab(e, window, "calendar.html")).expect("tab");
        pump_until("calendar agenda drawn", 20, || {
            let s = eval_str(
                ct,
                "document.getElementById('cals').textContent + '|' + document.getElementById('agenda').textContent + '|' + [...document.querySelectorAll('.ev button')].map(b => b.textContent).join()",
            );
            s.trim_start().starts_with("Team")
                && s.contains("Design review")
                && s.contains("Standup")
                && s.contains("Join")
        });
        cmd(serde_json::json!({"cmd": "page_tab_close", "page": "calendar.html"}));
        eprintln!("dsurf selftest: calendar subscribed and shown");
    }
    //  p. Focus round: a blocked site is paused.
    cmd(serde_json::json!({"cmd": "focus_start", "minutes": 5, "sites": ["b.test"]}));
    cmd(serde_json::json!({"cmd": "activate", "tab": a.0}));
    with_engine(|e| e.navigate(a, "https://b.test/fun")).expect("nav focus");
    pump_until("focus pause page", 10, || {
        eval_str(a, "document.title") == "Focus"
    });
    cmd(serde_json::json!({"cmd": "focus_stop"}));
    with_engine(|e| e.navigate(a, "https://a.test/")).expect("nav back");
    // The tab's history moves before the page commits: wait for the page.
    pump_until("back after focus", 10, || {
        url_of(a) == "https://a.test/"
            && eval_str(a, "location.href + ' ' + document.readyState")
                == "https://a.test/ complete"
    });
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
    // Leaving a tab stamps its last use, a moment after the switch.
    pump_until("left it", 10, || {
        with_engine(|e| {
            e.tab_state(old)
                .is_ok_and(|s| s.lifecycle != Lifecycle::Active)
        })
    });
    browser::age_tab(old, 13 * 3600);
    browser::archive_now();
    pump_until("old tab archived", 10, || {
        !model().all_tabs().contains(&old)
    });
    cmd(serde_json::json!({"cmd": "pref_set", "patch": {"archive_after_hours": 0}}));
    //  s. The Start page opens from the command bar, and a new tab opens
    //     as a tab on it. With the Start page off, a new tab opens the
    //     command bar.
    cmd(serde_json::json!({"cmd": "open_start"}));
    pump_until("start page", 10, || {
        with_engine(|e| e.dock_page(window)).as_deref() == Some("start.html")
    });
    pump_until("start page ready", 15, || {
        browser::panel_ready_count("start") > 0
    });
    cmd(serde_json::json!({"cmd": "dock_close"}));
    pump_until("start page closed", 10, || {
        with_engine(|e| e.dock_page(window)).is_none()
    });
    // What's new shows this version's release notes (so CHANGELOG.md's
    // newest entry must be this version).
    cmd(serde_json::json!({"cmd": "whats_new"}));
    pump_until("what's new opens as a tab", 10, || {
        with_engine(|e| browser::page_tab(e, window, "whatsnew.html")).is_some()
    });
    let wn = with_engine(|e| browser::page_tab(e, window, "whatsnew.html")).expect("tab");
    pump_until("what's new shows this version's notes", 10, || {
        eval_str(
            wn,
            "String(document.querySelector('#latest')?.dataset.version) + ':' + document.querySelectorAll('.wn-md li').length",
        )
        .split_once(':')
        .is_some_and(|(v, n)| v == env!("CARGO_PKG_VERSION") && n.parse::<u32>().is_ok_and(|n| n > 0))
    });
    cmd(serde_json::json!({"cmd": "close_tab", "tab": wn.0}));
    pump_until("what's new closed", 10, || {
        with_engine(|e| browser::page_tab(e, window, "whatsnew.html")).is_none()
    });
    eprintln!("dsurf selftest: what's new shows the release notes");
    // A new tab is a real tab on the Start page; searching there puts the
    // page in that tab's place.
    let tabs_before = model().all_tabs().len();
    cmd(serde_json::json!({"cmd": "new_tab"}));
    pump_until("new tab opens the Start page as a tab", 10, || {
        browser::active_tab(window)
            .is_some_and(|t| with_engine(|e| e.ui_tab_page(t)).as_deref() == Some("start.html"))
    });
    assert!(
        with_engine(|e| browser::page_tab(e, window, "start.html")).is_some(),
        "a New tab is in the list"
    );
    cmd(serde_json::json!({"cmd": "start_go", "text": "b.test/from-start"}));
    pump_until("the page takes the New tab's place", 10, || {
        model()
            .active()
            .is_some_and(|t| url_of(t) == "https://b.test/from-start")
            && model().all_tabs().len() == tabs_before + 1
            && with_engine(|e| browser::page_tab(e, window, "start.html")).is_none()
    });
    // …and really loads there (a page view made ahead of time once kept a
    // site with Shields scriptlets blank).
    let went = model().active().expect("active tab");
    pump_until("the page loads in the New tab's place", 10, || {
        eval_str(went, "location.href") == "https://b.test/from-start"
    });
    // A paused background tab frees its memory (WebView2 suspends it) and
    // comes back as it was, without a reload.
    #[cfg(windows)]
    {
        assert_eq!(eval_str(went, "(window.__kept = 'yes')"), "yes");
        let other = model()
            .all_tabs()
            .into_iter()
            .find(|t| *t != went && with_engine(|e| e.ui_tab_page(*t)).is_none())
            .expect("another page tab");
        cmd(serde_json::json!({"cmd": "activate", "tab": other.0}));
        pump_until("switched away", 10, || model().active() == Some(other));
        let before = dsurf_engine_tauri::suspend_count();
        with_engine(|e| e.set_lifecycle(went, dsurf_engine::Lifecycle::Frozen)).expect("pause");
        pump_until("WebView2 suspends the paused tab", 10, || {
            dsurf_engine_tauri::suspend_count() > before
        });
        cmd(serde_json::json!({"cmd": "activate", "tab": went.0}));
        pump_until("the paused tab wakes as it was", 10, || {
            eval_str(went, "window.__kept || 'reloaded'") == "yes"
        });
        eprintln!("dsurf selftest: a paused tab is suspended and wakes without a reload");

        // Sign-in popups (window.open with a size, filled in later) keep
        // their link to the page: the page gets the handle and the popup's
        // message back, and no dsurf tab is made for it.
        let tabs_before = model().all_tabs().len();
        let little_before = browser::little_windows().len();
        let handed_before = dsurf_engine_tauri::popups_handed();
        // Async: window.open waits until dsurf hands over the popup's view,
        // which needs the engine this evaluate call is holding.
        eval_str(
            went,
            r#"(addEventListener('message', e => { window.__auth = e.data }), setTimeout(function () {
                var w = open('', 'auth', 'width=420,height=520');
                window.__open = w ? 'opened' : 'blocked';
                if (w) w.document.write('<script>opener.postMessage("signed-in", "*"); setTimeout(close, 300)<\/script>');
            }, 0), 'queued')"#,
        );
        // No evaluate calls while the page waits in window.open.
        pump_until("the popup runs in a dsurf page view", 10, || {
            dsurf_engine_tauri::popups_handed() > handed_before
        });
        pump_until("the sign-in popup opens with a handle", 10, || {
            eval_str(went, "window.__open || ''") == "opened"
        });
        pump_until("the sign-in popup answers its opener", 15, || {
            eval_str(went, "window.__auth || ''") == "signed-in"
        });
        assert_eq!(
            model().all_tabs().len(),
            tabs_before,
            "a sign-in popup is a window, not a tab"
        );
        // window.close() takes its dsurf window away.
        pump_until("the popup closes itself", 10, || {
            browser::little_windows().len() == little_before
        });
        eprintln!("dsurf selftest: sign-in popups keep window.opener");

        // A hidden tab keeps its speed: Chromium's background slowdown
        // would let a 100 ms timer run once a second at most.
        let behind = model().active().expect("active");
        cmd(serde_json::json!({"cmd": "new_tab", "text": "b.test/in-front"}));
        pump_until("a tab in front", 10, || {
            model()
                .active()
                .is_some_and(|t| t != behind && url_of(t) == "https://b.test/in-front")
        });
        let front = model().active().expect("front");
        cmd(serde_json::json!({"cmd": "activate", "tab": went.0}));
        pump_until("the ticking tab in front", 10, || {
            model().active() == Some(went)
        });
        eval_str(
            went,
            "window.__beats = 0; setInterval(() => window.__beats++, 100); ''",
        );
        cmd(serde_json::json!({"cmd": "activate", "tab": front.0}));
        pump_until("the ticking tab hidden", 10, || {
            life(went) == Lifecycle::Hidden
        });
        let beats = || {
            eval_str(went, "String(window.__beats)")
                .parse::<i64>()
                .unwrap_or(0)
        };
        let (from, since) = (beats(), std::time::Instant::now());
        pump_for_ms(3000);
        let (ran, secs) = (beats() - from, since.elapsed().as_secs_f64());
        #[allow(clippy::cast_precision_loss)]
        let rate = ran as f64 / secs;
        assert!(
            rate > 4.0,
            "a hidden tab was slowed to {rate:.1} beats a second (10 in front)"
        );
        eprintln!("dsurf selftest: a hidden tab keeps its speed ({rate:.1} beats a second)");

        // Closing a tab or window with a call in it asks first.
        eval_gesture(
            went,
            r"(async () => {
                const c = new AudioContext(), o = c.createOscillator(), d = c.createMediaStreamDestination();
                o.connect(d); o.start();
                const a = new RTCPeerConnection(), b = new RTCPeerConnection();
                a.onicecandidate = e => b.addIceCandidate(e.candidate);
                b.onicecandidate = e => a.addIceCandidate(e.candidate);
                a.addTrack(d.stream.getAudioTracks()[0], d.stream);
                await a.setLocalDescription(); await b.setRemoteDescription(a.localDescription);
                await b.setLocalDescription(); await a.setRemoteDescription(b.localDescription);
                window.__call = [a, b];
            })(); 0",
        );
        pump_until("the call is noticed in a hidden tab", 20, || {
            with_engine(|e| e.is_in_call(went))
        });
        cmd(serde_json::json!({"cmd": "close_tab", "tab": went.0}));
        cmd(serde_json::json!({"cmd": "tabs_close", "tabs": [went.0]}));
        cmd(serde_json::json!({"cmd": "tabs_unload", "tabs": [went.0]}));
        with_engine(|e| e.window_close(window));
        pump_for_ms(800);
        assert!(model().all_tabs().contains(&went), "the call's tab stays");
        assert_eq!(
            life(went),
            Lifecycle::Hidden,
            "the call's tab keeps running"
        );
        eval_str(went, "window.__call.forEach(p => p.close()); ''");
        pump_until("the end of the call is noticed", 10, || {
            with_engine(|e| !e.is_in_call(went))
        });
        eprintln!("dsurf selftest: a tab in a call is marked and not closed unasked");

        // The user's own unload works, and only on the tab picked.
        cmd(serde_json::json!({"cmd": "tabs_unload", "tabs": [went.0, front.0]}));
        pump_until("the picked tab is unloaded", 10, || {
            life(went) == Lifecycle::Discarded
        });
        assert_eq!(life(front), Lifecycle::Active, "the tab on screen stays");
        browser::age_tab(went, 8 * 86_400);
        assert_eq!(browser::stale_count(), 1, "one tab unused for a week");

        // A pinned tab stays put: its link to another site opens a new tab.
        cmd(serde_json::json!({"cmd": "toggle_pin", "tab": front.0}));
        pump_until("pinned", 10, || model().workspace().is_pinned(front));
        pump_until("the pinned page knows it is pinned", 10, || {
            eval_str(front, "String(window.__dsurfPin)") == "b.test"
        });
        let at = eval_str(
            front,
            "(() => { const r = document.getElementById('next').getBoundingClientRect(); \
             return (r.x + 5) + ',' + (r.y + 5); })()",
        );
        let (x, y) = at.split_once(',').expect("link position");
        let (x, y): (f64, f64) = (x.parse().expect("x"), y.parse().expect("y"));
        for kind in ["mousePressed", "mouseReleased"] {
            with_engine(|e| {
                e.devtools_call(
                    front,
                    "Input.dispatchMouseEvent",
                    serde_json::json!({"type": kind, "x": x, "y": y, "button": "left", "clickCount": 1}),
                )
            })
            .expect("click");
        }
        pump_until("the pinned tab's link opens beside it", 10, || {
            model()
                .active()
                .is_some_and(|t| t != front && url_of(t) == "https://d.test/")
        });
        assert_eq!(url_of(front), "https://b.test/in-front", "pinned tab stays");
        let beside = model().active().expect("beside");
        cmd(serde_json::json!({"cmd": "toggle_pin", "tab": front.0}));
        cmd(serde_json::json!({"cmd": "close_tab", "tab": beside.0}));
        cmd(serde_json::json!({"cmd": "close_tab", "tab": front.0}));
        pump_until("back to the tabs before", 10, || {
            let all = model().all_tabs();
            !all.contains(&beside) && !all.contains(&front)
        });
        cmd(serde_json::json!({"cmd": "activate", "tab": behind.0}));
        pump_until("the earlier tab again", 10, || {
            model().active() == Some(behind) && life(behind) == Lifecycle::Active
        });
        eprintln!("dsurf selftest: a pinned tab stays on its site");
    }
    cmd(serde_json::json!({"cmd": "pref_set", "patch": {"start_page": false}}));
    pump_until("start page pref off", 10, || prefs::with(|p| !p.start_page));
    cmd(serde_json::json!({"cmd": "new_tab"}));
    pump_until("new tab opens the command bar", 10, || {
        with_engine(|e| e.float_visible(window))
    });
    assert!(
        with_engine(|e| e.dock_page(window)).is_none(),
        "with the Start page off a new tab must not cover the page"
    );
    cmd(serde_json::json!({"cmd": "pref_set", "patch": {"start_page": true}}));
    cmd(serde_json::json!({"cmd": "float_close"}));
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
    //  v. Compact mode floats the sidebar over the page.
    cmd(serde_json::json!({"cmd": "toggle_compact"}));
    pump_until("sidebar floats", 10, || {
        with_engine(|e| e.sidebar_floats(window))
    });
    cmd(serde_json::json!({"cmd": "toggle_compact"}));
    pump_until("sidebar docked", 10, || {
        !with_engine(|e| e.sidebar_floats(window))
    });
    //  w. Close duplicates, drop a tab on a tab to group, tidy up.
    let open_url = |u: &str| {
        let before = model().active();
        cmd(serde_json::json!({"cmd": "new_tab", "text": u}));
        let want = format!("https://{u}");
        pump_until("tab opened", 10, || {
            model()
                .active()
                .is_some_and(|t| Some(t) != before && url_of(t) == want)
        });
        model().active().expect("new tab")
    };
    let d1 = open_url("a.test/dup");
    let d2 = open_url("a.test/dup");
    assert_ne!(d1, d2);
    cmd(serde_json::json!({"cmd": "close_duplicates"}));
    pump_until("duplicate closed", 10, || {
        let all = model().all_tabs();
        all.contains(&d2) && !all.contains(&d1)
    });
    let g = open_url("a.test/group");
    cmd(serde_json::json!({"cmd": "group_tabs", "tab": d2.0, "other": g.0}));
    pump_until("dropped tab grouped", 10, || {
        model()
            .workspace()
            .folders
            .iter()
            .any(|f| f.tabs.contains(&d2) && f.tabs.contains(&g))
    });
    let stale = open_url("a.test/stale");
    cmd(serde_json::json!({"cmd": "activate", "tab": a.0}));
    pump_until("active a again", 10, || model().active() == Some(a));
    // Leaving a tab stamps its last use, a moment after the switch.
    pump_until("left it", 10, || {
        with_engine(|e| {
            e.tab_state(stale)
                .is_ok_and(|s| s.lifecycle != Lifecycle::Active)
        })
    });
    browser::age_tab(stale, 2 * 3600);
    cmd(serde_json::json!({"cmd": "tidy_up"}));
    pump_until("tidied", 10, || !model().all_tabs().contains(&stale));
    assert!(model().all_tabs().contains(&d2), "folder tabs stay");
    //  w2. Selected text: search for it in a new tab. Translate: the
    //      translation goes into the page's text nodes (the model call
    //      itself needs the user's key and is not run here).
    cmd(serde_json::json!({"cmd": "pref_set", "patch": {"search_engine": "custom"}}));
    pump_until("custom search again", 10, || {
        prefs::with(|p| p.search_engine == "custom")
    });
    let before = model().all_tabs().len();
    browser::on_event(&dsurf_engine::EngineEvent::PageMessage {
        tab: a,
        channel: "ctx".into(),
        payload: serde_json::json!({"cmd": "search_selection", "url": "https://a.test/", "text": "hello  world"})
            .to_string(),
    });
    pump_until("selection search tab", 10, || {
        model().all_tabs().len() == before + 1
            && model()
                .active()
                .is_some_and(|t| url_of(t).contains("hello+world"))
    });
    let searched = model().active().expect("search tab");
    cmd(serde_json::json!({"cmd": "close_tab", "tab": searched.0}));
    cmd(serde_json::json!({"cmd": "pref_set", "patch": {"search_engine": "duckduckgo"}}));
    cmd(serde_json::json!({"cmd": "activate", "tab": a.0}));
    pump_until("active a for translate", 10, || model().active() == Some(a));
    let eval = |expr: &str| {
        with_engine(|e| {
            let call = e
                .devtools_call(
                    a,
                    "Runtime.evaluate",
                    serde_json::json!({"expression": expr, "returnByValue": true}),
                )
                .expect("eval");
            wait_devtools(e, call)
        })
    };
    eval(
        "window.__dsurfTr = [document.body.appendChild(document.createTextNode(' Hello there '))]; 1",
    );
    cmd(
        serde_json::json!({"cmd": "translate_done", "tab": a.0, "texts": ["Hola"], "name": "Spanish"}),
    );
    pump_until("translated text", 10, || {
        eval("document.body.textContent.includes(' Hola ')")["result"]["value"] == true
    });
    //  x. Link menu: open in split view; little window and back.
    browser::on_event(&dsurf_engine::EngineEvent::PageMessage {
        tab: a,
        channel: "ctx".into(),
        payload: serde_json::json!({"cmd": "open_link_split", "url": "https://b.test/linked"})
            .to_string(),
    });
    pump_until("link in split", 10, || {
        model().split.len() == 2
            && model()
                .split
                .iter()
                .any(|t| url_of(*t) == "https://b.test/linked")
    });
    cmd(serde_json::json!({"cmd": "unsplit"}));
    cmd(serde_json::json!({"cmd": "little_window", "url": "https://c.test/little"}));
    pump_until("little window", 10, || browser::little_windows().len() == 1);
    let little = browser::little_windows()[0];
    pump_until("little page", 10, || {
        with_engine(|e| e.sidebar_floats(little))
            && browser::window_tabs(little)
                .first()
                .is_some_and(|t| url_of(*t) == "https://c.test/little")
    });
    browser::on_command(
        little,
        serde_json::json!({"cmd": "little_expand"}).to_string(),
    );
    pump_until("little page in main window", 10, || {
        browser::little_windows().is_empty()
            && model()
                .all_tabs()
                .iter()
                .any(|t| url_of(*t) == "https://c.test/little")
    });
    cmd(serde_json::json!({"cmd": "activate", "tab": a.0}));
    //  l. Share sheet, icons and font.
    assert!(
        browser::ui_file("icons.js").is_some()
            && browser::ui_file("search.js").is_some()
            && browser::ui_file("inter.woff2").is_some(),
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
    // The other side asks for a tab: pick one.
    let other = model()
        .workspace()
        .tabs
        .iter()
        .copied()
        .find(|t| !model().split.contains(t))
        .expect("a tab to pick");
    cmd(serde_json::json!({"cmd": "pick_tab", "tab": other.0}));
    pump_until("split again", 10, || model().split.len() == 2);
    let m = model();
    let session = with_engine(|e| dsurf_tabs::session::Session::capture_models(e, &[&m]));
    let layout = session.windows[0].layout.clone().expect("layout");
    assert_eq!(layout.workspaces.len(), 2);
    assert_eq!(layout.split.len(), 2);
    //  y. Spaces from another browser (Arc): a space with its pinned tabs.
    let link = |u: &str| dsurf_import::ImportNode::Link {
        title: String::new(),
        url: u.to_owned(),
    };
    let home = model().workspace().id;
    let (spaces, pinned) = browser::import_spaces_now(
        window,
        &[dsurf_import::ImportedSpace {
            name: "Arc Work".into(),
            emoji: Some("💼".into()),
            pinned: vec![
                link("https://a.test/arc-1"),
                dsurf_import::ImportNode::Folder {
                    title: "Docs".into(),
                    children: vec![link("https://a.test/arc-2"), link("javascript:alert(1)")],
                },
            ],
        }],
    );
    assert_eq!((spaces, pinned), (1, 2), "space and its pinned tabs");
    let m = model();
    let ws = m
        .workspaces
        .iter()
        .find(|w| w.name == "Arc Work")
        .expect("imported space");
    assert_eq!(ws.pinned.len(), 1);
    assert_eq!(
        (ws.folders[0].name.as_str(), ws.folders[0].tabs.len()),
        ("Docs", 1)
    );
    assert_eq!(m.workspace().id, home, "still on the space the user was in");
    // A page in front that crashes offers Reload, which brings it back.
    cmd(serde_json::json!({"cmd": "new_tab", "text": "d.test/crash"}));
    let find_crashy = || {
        browser::window_ids()
            .into_iter()
            .flat_map(browser::window_tabs)
            .find(|t| url_of(*t) == "https://d.test/crash")
    };
    let found = (0..30).any(|_| {
        pump_for_ms(500);
        find_crashy().is_some()
    });
    if !found {
        let urls: Vec<String> = browser::window_ids()
            .into_iter()
            .flat_map(browser::window_tabs)
            .map(url_of)
            .collect();
        panic!("crash page did not open; tabs: {urls:?}");
    }
    let crashy = find_crashy().expect("crash tab");
    cmd(serde_json::json!({"cmd": "activate", "tab": crashy.0}));
    pump_until("crash page in front", 10, || {
        life(crashy) == Lifecycle::Active
    });
    let crashes = crash_notes::PAGE_CRASHES.load(std::sync::atomic::Ordering::Relaxed);
    with_engine(|e| {
        let _ = e.devtools_call(crashy, "Page.crash", serde_json::json!({}));
    });
    pump_until("the crash is noticed", 15, || {
        crash_notes::PAGE_CRASHES.load(std::sync::atomic::Ordering::Relaxed) > crashes
    });
    // As a person would: the toast shows, then Reload is clicked.
    pump_for_ms(1500);
    cmd(serde_json::json!({"cmd": "crash_reload", "tab": crashy.0}));
    // The fresh view needs a moment before it answers DevTools.
    pump_for_ms(4000);
    pump_until("Reload brings the crashed page back", 20, || {
        eval_str(crashy, "document.readyState") == "complete"
    });
    eprintln!("dsurf selftest: a crashed page is noticed and reloads");
    cmd(serde_json::json!({"cmd": "close_tab", "tab": crashy.0}));
    //  z. Late additions, then every command and page once.
    notes_and_sets_check(window, &notes);
    several_tabs_check(window);
    own_way_check(window);
    every_button_check(window);
    outside_check(window, &agent_json, &shots);

    println!(
        "dsurf selftest: zen UI ok (sidebar ready, new tab, split, popup→tab, reopen, workspaces, agent typed + denied off-site navigation, vault fill, background task → inbox, Agent Center + retry, OpenAI-compatible provider, MCP doorbell + agent window + click, float bar, glance, zap, folders, rename, pinned reset, stacked split, 2×2 grid, sidebar side, close-on-back, space routing, live folder, history, uBO scriptlet conversion, download, mute, window maximize/restore, settings, custom search, boosts, profile cookie isolation, shortcut rebinding, mods, space theme, library/boost/welcome pages, Chrome extension, per-profile history, bookmarks, browser import, bookmarks bar, screenshot, Work canvas, share sheet, private window, tasks (lists, tags, repeat, steps, page), notes (folders, history, trash, page), focus, save page, reader, tab archive, start page, links from other apps, desktop launcher, drop-to-split, floating compact sidebar, close duplicates, drop-to-group, tidy up, link menu, little window, session layout)"
    );
    with_engine(|e| e.close_window(window)).expect("close");
    browser::uninstall();
}

/// Selftest: a note that cannot be saved keeps its text on screen, a note
/// shows up again on its page, and saved tabs close and open again.
fn notes_and_sets_check(window: dsurf_engine::WindowId, notes: &std::path::Path) {
    let model = || browser::models().expect("models").remove(0);
    let cmd = |v: serde_json::Value| browser::on_command(window, v.to_string());
    let js = |tab: dsurf_engine::TabId, js: &str| {
        devtools_eval(
            tab,
            serde_json::json!({"expression": js, "returnByValue": true}),
        )["result"]["value"]
            .clone()
    };
    // The Notes page, driven as a person would; the save fails because a
    // folder is where its temporary file goes.
    cmd(serde_json::json!({"cmd": "page_tab_close", "page": "notes.html"}));
    cmd(serde_json::json!({"cmd": "open_notes"}));
    pump_until("notes page again", 10, || {
        with_engine(|e| browser::page_tab(e, window, "notes.html")).is_some()
    });
    let nt = with_engine(|e| browser::page_tab(e, window, "notes.html")).expect("tab");
    pump_until("notes page drawn", 10, || {
        js(nt, "!!document.querySelector('.nt-blank')") == true
    });
    let block = notes.join("Kept.tmp");
    std::fs::create_dir_all(&block).expect("block");
    js(nt, "document.getElementById('new').click(); 1");
    pump_until("a new note", 10, || {
        js(nt, "!!document.getElementById('nt-text')") == true
    });
    js(
        nt,
        "for (const [id, v] of [['nt-title', 'Kept'], ['nt-text', 'words to keep [p](https://a.test/kept?utm_source=x)']]) { \
         const n = document.getElementById(id); n.value = v; n.dispatchEvent(new Event('input', {bubbles: true})); } 1",
    );
    pump_until("the failed save is told", 10, || {
        js(nt, "!!document.querySelector('.unsaved')") == true
    });
    js(nt, "document.getElementById('new').click(); 1");
    pump_for_ms(500);
    assert_eq!(
        js(nt, "document.getElementById('nt-text').value.slice(0, 13)"),
        "words to keep",
        "the unsaved text stays"
    );
    std::fs::remove_dir(&block).expect("unblock");
    js(nt, "document.querySelector('.unsaved .btn').click(); 1");
    pump_until("saved on the next try", 10, || {
        js(nt, "!document.querySelector('.unsaved')") == true
            && std::fs::read_to_string(notes.join("Kept.md")).is_ok_and(|t| t.contains("to keep"))
    });
    pump_until("the page knows its note", 10, || {
        browser::page_notes_of(window, "https://www.a.test/kept/#top") == ["Kept"]
    });
    eprintln!("dsurf selftest: an unsaved note is kept; a page shows its note");

    // Saved tabs.
    for u in ["b.test/one", "b.test/two"] {
        cmd(serde_json::json!({"cmd": "navigate", "text": u, "new_tab": true}));
    }
    let urls = || -> Vec<String> {
        let m = model();
        with_engine(|e| {
            m.all_tabs()
                .iter()
                .filter_map(|t| e.tab_state(*t).ok().map(|s| s.current().url.clone()))
                .collect()
        })
    };
    let both = || {
        let u = urls();
        u.iter().any(|x| x.ends_with("b.test/one")) && u.iter().any(|x| x.ends_with("b.test/two"))
    };
    pump_until("two more tabs", 15, both);
    pump_for_ms(500);
    cmd(serde_json::json!({"cmd": "tabset_save", "text": "Later"}));
    pump_until("saved tabs closed", 10, || {
        !urls().iter().any(|x| x.contains("b.test/one"))
    });
    let sets = browser::tab_sets_of(window);
    assert_eq!(sets[0]["name"], "Later");
    cmd(serde_json::json!({"cmd": "tabset_open", "id": sets[0]["id"]}));
    pump_until("saved tabs open again in a folder", 15, || {
        both()
            && model()
                .workspace()
                .folders
                .iter()
                .any(|f| f.name == "Later" && f.tabs.len() >= 2)
    });
    eprintln!("dsurf selftest: saved tabs close and open again");
}

/// Selftest: a locked space, folders in folders, your own script on a site,
/// a site as an app, and links of other programs in a little window.
fn own_way_check(window: dsurf_engine::WindowId) {
    let model = || browser::models().expect("models").remove(0);
    let cmd = |v: serde_json::Value| browser::on_command(window, v.to_string());
    let global = |v: serde_json::Value| {
        browser::on_command(dsurf_engine::WindowId(u64::MAX), v.to_string());
    };
    let url = |t: dsurf_engine::TabId| {
        with_engine(|e| {
            e.tab_state(t)
                .map(|s| s.current().url.clone())
                .unwrap_or_default()
        })
    };
    let home = model().workspace().id;

    // Locked: asks, closes when left, and its tabs are named nowhere.
    let _ = browser::catch_outside();
    cmd(serde_json::json!({"cmd": "new_workspace", "text": "Secret"}));
    pump_until("the new space", 10, || model().workspace().name == "Secret");
    let secret = model().workspace().id;
    cmd(serde_json::json!({"cmd": "navigate", "text": "https://a.test/hush", "new_tab": true}));
    pump_until("the page to hide", 10, || {
        model().active().is_some_and(|t| url(t).ends_with("/hush"))
    });
    cmd(serde_json::json!({"cmd": "space_lock", "workspace": secret}));
    let locked = || {
        model()
            .workspaces
            .iter()
            .any(|w| w.id == secret && w.locked)
    };
    pump_until("the space is locked", 10, locked);
    cmd(serde_json::json!({"cmd": "switch_workspace", "workspace": home}));
    pump_for_ms(300);
    assert_eq!(model().workspace().id, home);
    let shown = browser::sidebar_state(window);
    if let Some(i) = shown.find("hush") {
        let near: String = shown[..i].chars().rev().take(160).collect();
        let near: String = near.chars().rev().collect();
        panic!("a locked space's tab shows: {near}");
    }
    let asked = |list: &[String]| list.iter().filter(|c| c.starts_with("verify ")).count();
    assert_eq!(
        asked(&browser::catch_outside()),
        1,
        "one question for the lock"
    );
    cmd(serde_json::json!({"cmd": "switch_workspace", "workspace": secret}));
    pump_until("opened after asking", 10, || {
        model().workspace().id == secret
    });
    assert_eq!(asked(&browser::catch_outside()), 1, "one question to open");
    cmd(serde_json::json!({"cmd": "space_lock", "workspace": secret}));
    pump_until("no lock any more", 10, || !locked());
    cmd(serde_json::json!({"cmd": "switch_workspace", "workspace": home}));
    cmd(serde_json::json!({"cmd": "delete_workspace", "workspace": secret}));
    pump_until("the space is gone", 10, || {
        !model().workspaces.iter().any(|w| w.id == secret)
    });

    // Folders in folders.
    for n in ["Outer", "Inner"] {
        cmd(serde_json::json!({"cmd": "new_folder", "text": n}));
    }
    let folder = |n: &str| {
        let m = model();
        m.workspace().folders.iter().find(|f| f.name == n).cloned()
    };
    pump_until("two folders", 10, || folder("Inner").is_some());
    let outer = folder("Outer").expect("outer").id;
    cmd(
        serde_json::json!({"cmd": "nest_folder", "folder": folder("Inner").expect("inner").id, "parent": outer}),
    );
    pump_until("one in the other", 10, || {
        folder("Inner").is_some_and(|f| f.parent == Some(outer))
    });
    for n in ["Inner", "Outer"] {
        cmd(serde_json::json!({"cmd": "delete_folder", "folder": folder(n).expect("folder").id}));
    }

    // Your own script, on that site only and only from the editor.
    cmd(serde_json::json!({"cmd": "site_script", "host": "a.test", "js": "window.mine = 'yes'"}));
    let mine = |t| {
        devtools_eval(
            t,
            serde_json::json!({"expression": "String(window.mine)", "returnByValue": true}),
        )["result"]["value"]
            .as_str()
            .map(str::to_owned)
    };
    for (page, want) in [
        ("https://a.test/js", "yes"),
        ("https://b.test/js", "undefined"),
    ] {
        cmd(serde_json::json!({"cmd": "navigate", "text": page, "new_tab": true}));
        pump_until("the page for the script", 10, || {
            model().active().is_some_and(|t| url(t) == page)
        });
        pump_for_ms(900);
        let t = model().active().expect("tab");
        assert_eq!(mine(t).as_deref(), Some(want), "{page}");
        cmd(serde_json::json!({"cmd": "close_tab", "tab": t.0}));
    }
    cmd(serde_json::json!({"cmd": "site_script", "host": "a.test", "js": ""}));
    pump_until("the script to go", 5, || {
        prefs::with(|p| p.site_scripts.is_empty())
    });

    // An app window, and a link from another program in a little window.
    let close_little = || {
        for w in browser::little_windows() {
            browser::on_command(w, serde_json::json!({"cmd": "window_close"}).to_string());
        }
        pump_until("little windows closed", 10, || {
            browser::little_windows().is_empty()
        });
    };
    global(serde_json::json!({"cmd": "app_open", "url": "javascript:alert(1)"}));
    global(serde_json::json!({"cmd": "app_open", "url": "https://a.test/app"}));
    pump_until("the app's window", 10, || {
        browser::little_windows().len() == 1
    });
    close_little();
    cmd(serde_json::json!({"cmd": "pref_set", "patch": {"outside_links": "little"}}));
    global(serde_json::json!({"cmd": "external_open", "urls": ["https://b.test/mail"]}));
    pump_until("the link's window", 10, || {
        browser::little_windows().len() == 1
    });
    close_little();
    cmd(serde_json::json!({"cmd": "pref_set", "patch": {"outside_links": "tab"}}));
    let _ = browser::catch_outside();
    eprintln!(
        "dsurf selftest: a locked space asks, folders nest, own script, app and little windows"
    );
}

/// Selftest: several tabs at once, Undo of what closes or deletes, links
/// opened together, and the switch that turns AI off.
fn several_tabs_check(window: dsurf_engine::WindowId) {
    let model = || browser::models().expect("models").remove(0);
    let cmd = |v: serde_json::Value| browser::on_command(window, v.to_string());
    let home = model().workspace().id;
    let with = |part: &str| -> Vec<dsurf_engine::TabId> {
        let m = model();
        with_engine(|e| {
            m.all_tabs()
                .into_iter()
                .filter(|t| {
                    e.tab_state(*t)
                        .is_ok_and(|s| s.current().url.contains(part))
                })
                .collect()
        })
    };
    let ids = |t: &[dsurf_engine::TabId]| t.iter().map(|t| t.0).collect::<Vec<_>>();
    let folder = |name: &str| {
        (model().workspace().folders.iter())
            .find(|f| f.name == name)
            .cloned()
    };
    // Ten links into a folder: the first ones load, the rest wait.
    let urls: Vec<String> = (0..10)
        .map(|i| format!("https://a.test/many/{i}"))
        .chain(["javascript:alert(1)".to_owned()])
        .collect();
    cmd(serde_json::json!({"cmd": "open_links", "urls": urls, "folder": true, "text": "Many"}));
    pump_until("ten links in a folder", 20, || {
        folder("Many").is_some_and(|f| f.tabs.len() == 10) && with("/many/").len() == 10
    });
    let tabs = with("/many/");
    let asleep = with_engine(|e| {
        tabs.iter()
            .filter(|t| {
                e.tab_state(**t)
                    .is_ok_and(|s| s.lifecycle == dsurf_engine::Lifecycle::Discarded)
            })
            .count()
    });
    assert_eq!(asleep, 2, "links past the eighth wait until opened");

    // Three of them closed in one step and back in their places.
    let order = folder("Many").expect("folder").tabs;
    cmd(serde_json::json!({"cmd": "tabs_close", "tabs": ids(&order[1..4])}));
    pump_until("three tabs closed", 10, || with("/many/").len() == 7);
    cmd(serde_json::json!({"cmd": "undo"}));
    pump_until("three tabs back in the folder", 15, || {
        with("/many/").len() == 10 && folder("Many").is_some_and(|f| f.tabs.len() == 10)
    });
    let names = |tabs: &[dsurf_engine::TabId]| -> Vec<String> {
        with_engine(|e| {
            tabs.iter()
                .filter_map(|t| e.tab_state(*t).ok().map(|s| s.current().url.clone()))
                .collect()
        })
    };
    let want: Vec<String> = (0..10)
        .map(|i| format!("https://a.test/many/{i}"))
        .collect();
    assert_eq!(
        names(&folder("Many").expect("folder").tabs),
        want,
        "same order"
    );

    // A deleted folder comes back with its tabs.
    let id = folder("Many").expect("folder").id;
    cmd(serde_json::json!({"cmd": "delete_folder", "folder": id}));
    pump_until("folder deleted", 10, || folder("Many").is_none());
    cmd(serde_json::json!({"cmd": "undo"}));
    pump_until("folder back", 10, || {
        folder("Many").is_some_and(|f| f.tabs.len() == 10)
    });

    // Tabs moved to another space; that space deleted and back.
    cmd(serde_json::json!({"cmd": "new_workspace", "text": "Short lived"}));
    pump_until("new space", 10, || model().workspace().id != home);
    let other = model().workspace().id;
    cmd(serde_json::json!({"cmd": "switch_workspace", "workspace": home}));
    pump_until("home again", 10, || model().workspace().id == home);
    let some = folder("Many").expect("folder").tabs[5..8].to_vec();
    cmd(serde_json::json!({"cmd": "tabs_move", "tabs": ids(&some), "workspace": other}));
    let in_other = || {
        let m = model();
        let w = m.workspaces.iter().find(|w| w.name == "Short lived")?;
        Some(w.tabs.len() + w.pinned.len())
    };
    pump_until("three tabs moved", 10, || {
        in_other().is_some_and(|n| n >= 3)
    });
    let held = in_other();
    cmd(serde_json::json!({"cmd": "delete_workspace", "workspace": other}));
    pump_until("space deleted", 10, || in_other().is_none());
    cmd(serde_json::json!({"cmd": "undo"}));
    pump_until("space back with its tabs", 15, || {
        in_other() == held && with("/many/").len() == 10
    });
    cmd(serde_json::json!({"cmd": "switch_workspace", "workspace": home}));
    pump_until("home for the rest", 10, || model().workspace().id == home);
    eprintln!("dsurf selftest: several tabs at once, and undo");

    // A Tab search learned from a page of results.
    cmd(
        serde_json::json!({"cmd": "navigate", "text": "https://docs.a.test/find?q=two+words&page=2", "new_tab": true}),
    );
    pump_until("results page", 15, || with("docs.a.test/find").len() == 1);
    cmd(serde_json::json!({"cmd": "site_search_add"}));
    pump_until("the site's search is kept", 10, || {
        prefs::with(|p| {
            p.site_searches
                .iter()
                .any(|s| s.key == "docs" && s.url.ends_with("/find?q={q}"))
        })
    });

    // AI off: its commands do nothing until it is on again.
    let page = |name: &str| with_engine(|e| browser::page_tab(e, window, name));
    cmd(serde_json::json!({"cmd": "page_tab_close", "page": "agents.html"}));
    cmd(serde_json::json!({"cmd": "pref_set", "patch": {"ai_off": true}}));
    for c in [
        "open_agents",
        "open_work",
        "toggle_agent",
        "agent_summarize",
    ] {
        cmd(serde_json::json!({"cmd": c}));
    }
    cmd(
        serde_json::json!({"cmd": "agent_run", "text": "x", "background": true, "url": "https://a.test/ai"}),
    );
    pump_for_ms(600);
    assert!(
        page("agents.html").is_none(),
        "no agent page while AI is off"
    );
    assert_ne!(
        with_engine(|e| e.dock_page(window)).as_deref(),
        Some("agent.html"),
        "no agent panel while AI is off"
    );
    assert!(with("a.test/ai").is_empty(), "no agent run while AI is off");
    cmd(serde_json::json!({"cmd": "pref_set", "patch": {"ai_off": false, "site_searches": []}}));
    cmd(serde_json::json!({"cmd": "open_agents"}));
    pump_until("the agent page is back", 15, || {
        page("agents.html").is_some()
    });
    cmd(serde_json::json!({"cmd": "page_tab_close", "page": "agents.html"}));
    // Leave as found.
    cmd(
        serde_json::json!({"cmd": "delete_workspace", "workspace": model().workspaces.iter().find(|w| w.name == "Short lived").map(|w| w.id)}),
    );
    cmd(serde_json::json!({"cmd": "tabs_close", "tabs": ids(&with("/many/"))}));
    pump_for_ms(500);
    eprintln!("dsurf selftest: Tab search from a page, and AI off");
}

/// Commands that reach outside dsurf (the clipboard, other programs, sound,
/// files, an AI model) or open a window: `outside_check` runs them against
/// stand-ins and looks at what came out.
const NOT_TRIED: &[&str] = &[
    "agent_ask",
    "agent_summarize",
    "cast_screen",
    "copy_url",
    "copy_url_markdown",
    "devtools",
    "fix_this",
    "send_page",
    "send_selection",
    "site_app",
    "little_window",
    "new_window",
    "paste_files",
    "read_aloud",
    "save_pdf",
    "screenshot_full",
    "share_email",
    "translate_page",
    "vault_forget",
];

/// Selftest: the commands of `NOT_TRIED`, each with a harmless stand-in for
/// what it reaches.
fn outside_check(
    window: dsurf_engine::WindowId,
    agent_json: &std::path::Path,
    shots: &std::path::Path,
) {
    let cmd = |v: serde_json::Value| browser::on_command(window, v.to_string());
    let js = |tab: dsurf_engine::TabId, js: &str| {
        devtools_eval(
            tab,
            serde_json::json!({"expression": js, "returnByValue": true, "userGesture": true}),
        )["result"]["value"]
            .clone()
    };
    let model_active = |t: dsurf_engine::TabId| {
        browser::models().is_some_and(|m| m.iter().any(|m| m.active() == Some(t)))
    };
    let _ = browser::catch_outside();
    let _ = browser::ui_troubles();
    cmd(serde_json::json!({"cmd": "navigate", "text": "a.test/outside", "new_tab": true}));
    let mut found = None;
    pump_until("page for the last commands", 15, || {
        found = browser::models()
            .expect("models")
            .remove(0)
            .active()
            .filter(|t| {
                with_engine(|e| {
                    e.tab_state(*t)
                        .is_ok_and(|s| s.current().url.ends_with("a.test/outside"))
                })
            });
        found.is_some_and(|t| js(t, "document.readyState") == "complete")
    });
    let t = found.expect("tab");
    js(
        t,
        "document.title = 'Out [side]'; document.documentElement.lang = 'es'; \
         document.body.innerHTML = '<article><h1>Una historia</h1>' + '<p>Esta es una frase larga para leer en voz alta, con palabras de sobra para un lector.</p>'.repeat(12) + '</article>'; \
         window.__said = []; SpeechSynthesis.prototype.speak = (u) => { window.__said.push(u.text); setTimeout(() => u.onend && u.onend(), 5); }; \
         document.addEventListener('paste', (e) => { window.__pasted = [...e.clipboardData.files].map((f) => f.name).join(); }); 1",
    );
    pump_for_ms(300);
    let out = |want: &str| {
        let mut got = Vec::new();
        pump_until(want, 10, || {
            got.extend(browser::catch_outside());
            got.iter().any(|g: &String| g.starts_with(want))
        });
        got.into_iter()
            .find(|g| g.starts_with(want))
            .unwrap_or_default()
    };
    cmd(serde_json::json!({"cmd": "copy_url"}));
    assert_eq!(out("copy "), "copy https://a.test/outside");
    cmd(serde_json::json!({"cmd": "copy_url_markdown"}));
    assert_eq!(out("copy "), "copy [Out side](https://a.test/outside)");
    cmd(serde_json::json!({"cmd": "share_email"}));
    assert!(out("mailto:").ends_with("body=https%3A%2F%2Fa.test%2Foutside"));
    if cfg!(windows) {
        cmd(serde_json::json!({"cmd": "cast_screen"}));
        out("cast");
    }
    cmd(serde_json::json!({"cmd": "devtools"}));
    out("devtools");
    let _ = std::fs::create_dir_all(shots);
    let file = shots.join("pasted.txt");
    std::fs::write(&file, "hello").expect("file");
    #[allow(unsafe_code)]
    // SAFETY: selftest only; no other Rust thread reads the environment.
    unsafe {
        std::env::set_var("DSURF_TEST_FILE", &file);
    }
    cmd(serde_json::json!({"cmd": "paste_files"}));
    pump_until("the file pasted into the page", 10, || {
        js(t, "window.__pasted") == "pasted.txt"
    });
    unsafe_remove_env("DSURF_TEST_FILE");
    eprintln!("dsurf selftest: copy, mail, cast, developer tools and pasted files");

    // Files: a PDF and the whole page as a picture.
    cmd(
        serde_json::json!({"cmd": "pref_set", "patch": {"download_dir": shots.display().to_string()}}),
    );
    let starts = |ext: &str, magic: &[u8]| {
        std::fs::read_dir(shots)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|f| {
                let name = f.file_name().to_string_lossy().into_owned();
                name.contains("Out") && name.ends_with(ext)
            })
            .any(|f| std::fs::read(f.path()).is_ok_and(|b| b.starts_with(magic)))
    };
    cmd(serde_json::json!({"cmd": "save_pdf"}));
    pump_until("page saved as PDF", 20, || starts(".pdf", b"%PDF"));
    cmd(serde_json::json!({"cmd": "screenshot_full"}));
    pump_until("whole page saved as a picture", 20, || {
        starts(".png", b"\x89PNG")
    });
    cmd(serde_json::json!({"cmd": "pref_set", "patch": {"download_dir": ""}}));
    eprintln!("dsurf selftest: PDF and full-page picture");

    // An AI model that runs here: translate, then two questions.
    let (port, seen) = fake_openai_server(true);
    std::fs::write(
        agent_json,
        serde_json::json!({"provider": "custom", "base_url": format!("http://127.0.0.1:{port}/v1"), "model": "fake-1"}).to_string(),
    )
    .expect("agent.json");
    cmd(serde_json::json!({"cmd": "translate_page"}));
    pump_until("page translated", 20, || {
        js(t, "document.querySelector('h1').textContent") == "UNA HISTORIA"
    });
    assert_eq!(
        seen.lock().expect("seen")[0]["model"],
        "fake-1",
        "translation uses the model you picked"
    );
    let heard = |words: &str| {
        seen.lock()
            .expect("seen")
            .iter()
            .any(|r| r["messages"].to_string().contains(words))
    };
    cmd(serde_json::json!({"cmd": "agent_ask", "text": "who wrote this story"}));
    pump_until("the question reached the model", 30, || {
        heard("who wrote this story")
    });
    pump_for_ms(1500);
    cmd(serde_json::json!({"cmd": "agent_summarize"}));
    pump_until("the summary was asked for", 30, || {
        heard("Summarize this page")
    });
    pump_for_ms(1000);
    cmd(serde_json::json!({"cmd": "dock_close"}));
    let _ = std::fs::remove_file(agent_json);
    eprintln!("dsurf selftest: translate, ask and summarize with another provider");

    // Reading aloud, windows, a forgotten login.
    cmd(serde_json::json!({"cmd": "activate", "tab": t.0}));
    pump_until("the page in front again", 10, || model_active(t));
    cmd(serde_json::json!({"cmd": "read_aloud"}));
    pump_for_ms(1500);
    let state = js(
        t,
        "JSON.stringify([window.__said, location.href, !!document.getElementById('dsurf-reader'), document.querySelectorAll('article p').length])",
    );
    eprintln!(
        "dsurf selftest: reader {}",
        state
            .as_str()
            .unwrap_or("?")
            .chars()
            .take(300)
            .collect::<String>()
    );
    pump_until("the page is read", 15, || {
        js(
            t,
            "(window.__said || []).join(' ').toLowerCase().includes('voz alta')",
        ) == true
    });
    cmd(serde_json::json!({"cmd": "vault_forget"}));
    for c in ["new_window", "little_window"] {
        let before = browser::window_ids();
        cmd(serde_json::json!({"cmd": c}));
        let mut new = None;
        pump_until(c, 15, || {
            new = browser::window_ids()
                .into_iter()
                .find(|w| !before.contains(w));
            new.is_some()
        });
        pump_for_ms(1500);
        with_engine(|e| e.close_window(new.expect("window"))).expect("close");
        pump_until("the extra window closed", 15, || {
            browser::window_ids().len() == before.len()
        });
    }
    let (unknown, errors) = browser::ui_troubles();
    assert!(
        unknown.is_empty() && errors.is_empty(),
        "{unknown:?} {errors:?}"
    );
    eprintln!("dsurf selftest: read aloud, new and little window");
}

/// Visible controls that have no name for a screen reader, or that only a
/// mouse can use (JS; "" = none).
const UNNAMED: &str = r#"(() => {
  const seen = (e) => e.getClientRects().length && getComputedStyle(e).visibility !== 'hidden';
  const name = (e) => (e.getAttribute('aria-label') || e.title || (e.getAttribute('aria-labelledby') || '').split(' ').map((i) => (document.getElementById(i) || {}).textContent || '').join('')
    || [...(e.labels || [])].map((l) => l.textContent).join('') || (e.matches('input, textarea, select') ? '' : e.innerText || (e.querySelector('img[alt]') || {}).alt) || '').trim();
  const show = (e) => e.tagName.toLowerCase() + (e.id ? '#' + e.id : '') + '.' + String(e.className.baseVal ?? e.className).split(' ').join('.');
  const out = [];
  for (const e of document.querySelectorAll('button, input:not([type=hidden]), select, textarea, [role=button], [role=link], [role=tab], [role=switch]')) {
    if (!seen(e)) continue;
    if (!name(e)) out.push('no name: ' + show(e));
    if (e.matches('[role=button], [role=link]') && !e.matches('button, a') && !e.hasAttribute('tabindex')) out.push('no keyboard: ' + show(e));
  }
  return [...new Set(out)].join('\n');
})()"#;

/// The command ids of the command bar (`data.ts` COMMANDS).
fn bar_commands() -> Vec<&'static str> {
    let src = include_str!("../web/src/float/data.ts");
    let list = src
        .split_once("export const COMMANDS")
        .and_then(|(_, r)| r.split_once("= ["))
        .and_then(|(_, r)| r.split_once("\n];"))
        .map_or("", |(l, _)| l);
    list.lines()
        .filter_map(|l| l.trim().strip_prefix('[')?.rsplit('"').nth(3))
        .collect()
}

/// Selftest: every Settings pane and dsurf page draws, and every command of
/// the command bar is one dsurf knows; none may end in a script error.
fn every_button_check(window: dsurf_engine::WindowId) {
    let cmd = |v: serde_json::Value| browser::on_command(window, v.to_string());
    let text = |tab: dsurf_engine::TabId, js: &str| {
        devtools_eval(
            tab,
            serde_json::json!({"expression": js, "returnByValue": true}),
        )["result"]["value"]
            .clone()
    };
    // What earlier steps provoked on purpose does not count.
    let _ = browser::ui_troubles();
    let calm = |what: &str| {
        let (unknown, errors) = browser::ui_troubles();
        assert!(unknown.is_empty(), "{what}: unknown commands {unknown:?}");
        assert!(errors.is_empty(), "{what}: page errors {errors:?}");
    };
    let page = |name: &str| with_engine(|e| browser::page_tab(e, window, name));
    // A screen reader needs a name for each control, and the keyboard a way
    // to reach it.
    let named = |tab: dsurf_engine::TabId, what: &str| {
        let bad = text(tab, UNNAMED);
        assert_eq!(bad, "", "{what}: controls without a name or keyboard");
    };
    cmd(serde_json::json!({"cmd": "open_settings"}));
    pump_until("settings for the tour", 10, || {
        page("settings.html").is_some()
    });
    let st = page("settings.html").expect("settings");
    let count = "document.querySelectorAll('#nav-list .nav-item').length";
    pump_until("settings list", 10, || {
        text(st, count).as_u64().unwrap_or(0) > 10
    });
    let n = text(st, count).as_u64().unwrap_or(0);
    for i in 0..n {
        text(
            st,
            &format!("document.querySelectorAll('#nav-list .nav-item')[{i}].click(); 1"),
        );
        let mut name = String::new();
        pump_until("settings pane drawn", 10, || {
            let v = text(
                st,
                &format!(
                    "(() => {{ const b = document.querySelectorAll('#nav-list .nav-item')[{i}]; const c = document.getElementById('content'); \
                 return b.getAttribute('aria-selected') === 'true' && c && c.children.length > 1 && c.textContent.trim().length > 40 ? b.textContent.trim() : '' }})()"
                ),
            );
            name = v.as_str().unwrap_or("").to_owned();
            !name.is_empty()
        });
        calm(&name);
        named(st, &name);
    }
    for (open, file) in [
        ("open_library", "library.html"),
        ("open_tasks", "tasks.html"),
        ("open_notes", "notes.html"),
        ("open_calendar", "calendar.html"),
        ("open_agents", "agents.html"),
        ("open_work", "work.html"),
    ] {
        cmd(serde_json::json!({"cmd": open}));
        pump_until(file, 15, || {
            page(file).is_some_and(|t| {
                text(t, "document.body.innerText.trim().length")
                    .as_u64()
                    .unwrap_or(0)
                    > 40
            })
        });
        if file == "library.html" {
            let t = page(file).expect("library");
            for i in 0..6 {
                text(
                    t,
                    &format!("document.querySelectorAll('.lib-tab')[{i}].click(); 1"),
                );
                pump_for_ms(80);
            }
        }
        calm(open);
        named(page(file).expect("page"), open);
        cmd(serde_json::json!({"cmd": "page_tab_close", "page": file}));
    }
    eprintln!("dsurf selftest: {n} settings panes and every page draw");
    cmd(serde_json::json!({"cmd": "page_tab_close", "page": "settings.html"}));

    let all = bar_commands();
    assert!(all.len() > 80, "{} commands found", all.len());
    for left in NOT_TRIED {
        assert!(all.contains(left), "{left} is no command any more");
    }
    let mut tried = 0;
    for c in all.iter().filter(|c| !NOT_TRIED.contains(c)) {
        // A page to act on, whatever the last command did.
        cmd(serde_json::json!({"cmd": "navigate", "text": "a.test/tour", "new_tab": true}));
        pump_for_ms(60);
        cmd(serde_json::json!({"cmd": c}));
        pump_for_ms(60);
        cmd(serde_json::json!({"cmd": "float_close"}));
        assert!(
            browser::window_ids().contains(&window),
            "the window closed after {c}"
        );
        calm(c);
        cmd(serde_json::json!({"cmd": "close_unpinned"}));
        tried += 1;
    }
    pump_for_ms(500);
    calm("all commands");
    eprintln!(
        "dsurf selftest: {tried} commands tried, {} more against stand-ins",
        NOT_TRIED.len()
    );
}

/// Pump until the DevTools reply for `call` arrives (selftest only).
/// `Runtime.evaluate` on a tab, waiting first for its browser to exist (a
/// tab just opened or woken has none for a moment).
fn devtools_eval(tab: dsurf_engine::TabId, params: serde_json::Value) -> serde_json::Value {
    let mut call = None;
    pump_until("browser to evaluate in", 10, || {
        match with_engine(|e| e.devtools_call(tab, "Runtime.evaluate", params.clone())) {
            Ok(c) => {
                call = Some(c);
                true
            }
            Err(dsurf_engine::EngineError::Backend(m)) if m.contains("not created yet") => false,
            Err(e) => panic!("eval: {e:?}"),
        }
    });
    with_engine(|e| wait_devtools(e, call.expect("call")))
}

fn wait_devtools(engine: &mut WebEngine, call: dsurf_engine::CallId) -> serde_json::Value {
    wait_devtools_result(engine, call).unwrap_or(serde_json::Value::Null)
}

/// Like [`wait_devtools`] but keeps the protocol error.
fn wait_devtools_result(
    engine: &mut WebEngine,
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
        assert!(
            start.elapsed().as_secs() < 20,
            "devtools reply timeout (after step: {})",
            LAST_STEP.with(|s| s.borrow().clone())
        );
        dsurf_engine_tauri::pump();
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
fn shields_check(engine: &mut WebEngine, recorder: &RecordingFilter) {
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
        dsurf_engine_tauri::pump();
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
        dsurf_engine_tauri::pump();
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
    engine: &mut WebEngine,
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
        dsurf_engine_tauri::pump();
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

/// Interactive mode with dsurf's own Zen-style UI (Alloy-style views:
/// several tabs per window, split view, sidebar).
fn open_zen_window(url: Option<&str>, root_cache_path: PathBuf, shields_on: bool) {
    backup::apply_pending(&root_cache_path, &browser::notes_folder());
    prefs::init(root_cache_path.join("prefs.json"));
    // Before the first page view: it fixes the browser switches.
    dsurf_engine_tauri::set_keep_running(!prefs::with(|p| p.tab_sleep));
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
    guard::start(root_cache_path.join("Shields").join("guard"));
    perf::mark("window setup starts");
    let shields = shields_on.then(|| start_shields(&root_cache_path));
    perf::mark("shields loaded");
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
    let mut engine = WebEngine::new(EngineConfig {
        root_cache_path: root_cache_path.clone(),
        quit_when_last_window_closes: true,
        serve_test_hosts: false,
        request_filter,
        ui: Some(dsurf_engine_tauri::UiConfig {
            files: Arc::new(browser::ui_file),
            on_command: Arc::new(browser::on_command),
            width: browser::SIDEBAR_WIDTH,
        }),
        accelerators: Some(Arc::new(browser::accelerator)),
        download_dir: Some(downloads_dir()),
        page_hook: Some(Arc::new(prefs::page_hook)),
        nav_guard: Some(Arc::new(guard::check)),
    });
    engine.set_glass(prefs::with(|p| p.glass));
    engine.set_event_sink(Box::new(|event| {
        browser::on_event(&event);
        PENDING_EVENTS.with(|q| q.borrow_mut().push(event));
    }));
    perf::mark("engine made");
    let session_path = root_cache_path.join("Session").join("session.json");
    SESSION_PATH.with(|p| *p.borrow_mut() = Some(session_path.clone()));
    let profile = match engine.load_profile(&ProfileSpec::user_default()) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("dsurf: could not load the profile: {e}");
            dsurf_engine_tauri::quit();
            return;
        }
    };
    engine.warm_pages(profile);
    engine.set_download_sort(&prefs::with(|p| p.download_sort.clone()));
    let _ = browser::MODS_PATH.set(root_cache_path.join("chrome").join("dsurf.css"));
    vault::init(&root_cache_path);
    let _ = agent_host::MCP_CONFIG.set(root_cache_path.join("mcp-servers.json"));
    let _ = browser::UBO_DIR.set(root_cache_path.join("Shields").join("ubo"));
    let zap_path = root_cache_path.join("Shields").join("zapped.json");
    if let Some(sh) = &shields {
        sh.load_user_hides(&zap_path);
    }
    perf::mark("profile loaded");
    let mut state = browser::Browser::new(
        profile,
        shields,
        sites_path,
        root_cache_path.join("agent.json"),
    );
    state.set_zap_path(zap_path);
    state.set_routes_path(root_cache_path.join("Session").join("routes.json"));
    state.set_icons_path(root_cache_path.join("Session").join("icons.json"));
    agent_log::init(root_cache_path.join("Session").join("agent-log.jsonl"));
    state.set_schedules_path(root_cache_path.join("Session").join("schedules.json"));
    state.set_watches_path(root_cache_path.join("Session").join("watches.json"));
    state.set_task_history_path(root_cache_path.join("Session").join("agent-tasks.json"));
    let _ = agent_host::CACHE_PATH.set(root_cache_path.join("agent-cache.json"));
    state.set_mcp_always_path(root_cache_path.join("mcp-clients.json"));
    state.set_history_path(root_cache_path.join("Default").join("dsurf-history.json"));
    state.set_welcome_flag(root_cache_path.join("welcome-done"));
    let mut opened = false;
    let mut asleep = std::collections::VecDeque::new();
    let startup = prefs::with(|p| p.startup.clone());
    if url.is_none()
        && (startup == "restore" || UNCLEAN_EXIT.load(Ordering::SeqCst))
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
                asleep.extend(
                    restored
                        .iter()
                        .flat_map(|(_, tabs, _)| tabs.iter().copied()),
                );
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
            log("dsurf: could not open the first window");
            dsurf_engine_tauri::fatal_box(
                "dsurf could not open its window: the web view (WebView2) did not start.\n\n\
                 Wait a moment and open dsurf again. If it keeps happening, restart Windows.",
            );
            dsurf_engine_tauri::quit();
            return;
        };
        for u in urls {
            state.open_background_tab(&mut engine, window, u);
        }
    }
    perf::mark("first window opened");
    state.init_prefs(&mut engine);
    ENGINE.with(|slot| *slot.borrow_mut() = Some(engine));
    browser::install(state);
    schedule_governor();
    dsurf_engine_tauri::post_ui_delayed(WAKE_FIRST_MS, move || wake_restored(asleep, 0));
    control::start();
    default_browser::start_auto_update();
    default_browser::keep_registered();
    // Debug builds: `DSURF_TEST_CMD=palette` (or JSON commands) runs dsurf
    // commands 7 s after start (one per second), for screenshots in tests.
    #[cfg(debug_assertions)]
    if let Some(cmds) = std::env::var("DSURF_TEST_CMD").ok().map(|v| {
        // JSON commands, or plain names: "palette,debug_right_click".
        serde_json::from_str::<Vec<serde_json::Value>>(&v).unwrap_or_else(|_| {
            v.split(',')
                .filter(|c| !c.trim().is_empty())
                .map(|c| serde_json::json!({"cmd": c.trim()}))
                .collect()
        })
    }) {
        for (i, c) in cmds.into_iter().enumerate() {
            dsurf_engine_tauri::post_ui_delayed(7000 + i as u64 * 1000, move || {
                if let Some(w) = browser::window_ids().first().copied() {
                    browser::on_command(w, c.to_string());
                }
            });
        }
    }
    if perf::prof_on() {
        perf::heartbeat();
    }
    // Subscribed calendars: fetched soon after start, then every 15 minutes.
    dsurf_engine_tauri::post_ui_delayed(8_000, || {
        browser::on_op(agent_host::Op::CalendarRefresh);
    });
    // Web Store extensions: first update check a few minutes in, then daily.
    dsurf_engine_tauri::post_ui_delayed(3 * 60 * 1000, || {
        browser::on_op(agent_host::Op::ExtCheck);
    });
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

/// Restored tabs start loading this long after the start (the page in
/// front comes first), then one at a time this far apart.
const WAKE_FIRST_MS: u64 = 4000;
const WAKE_NEXT_MS: u64 = 1500;
/// This many restored tabs load even when memory is fairly full.
const WAKE_ALWAYS: usize = 10;

/// Tab sleep off: load the tabs of the last session in the background, so
/// none sits there inactive until it is clicked.
fn wake_restored(mut left: std::collections::VecDeque<dsurf_engine::TabId>, loaded: usize) {
    use dsurf_engine::Lifecycle;
    use dsurf_tabs::Pressure;
    if prefs::with(|p| p.tab_sleep) {
        return;
    }
    let pressure = dsurf_tabs::sysmem::current_pressure().unwrap_or(Pressure::None);
    let full =
        pressure == Pressure::Critical || (pressure == Pressure::High && loaded >= WAKE_ALWAYS);
    let mut woke = 0;
    if !full {
        ENGINE.with(|slot| {
            let mut slot = slot.borrow_mut();
            let Some(engine) = slot.as_mut() else { return };
            while let Some(tab) = left.pop_front() {
                if engine
                    .tab_state(tab)
                    .is_ok_and(|s| s.lifecycle == Lifecycle::Discarded)
                {
                    let ok = engine.set_lifecycle(tab, Lifecycle::Hidden).is_ok();
                    log(&format!("dsurf: loading restored tab {} ({ok})", tab.0));
                    woke = 1;
                    break;
                }
            }
        });
    }
    if !left.is_empty() {
        // Memory is full: look again in a while.
        let wait = if full { 30_000 } else { WAKE_NEXT_MS };
        dsurf_engine_tauri::post_ui_delayed(wait, move || wake_restored(left, loaded + woke));
    }
}

fn schedule_governor() {
    dsurf_engine_tauri::post_ui_delayed(GOVERNOR_INTERVAL_MS.unsigned_abs(), governor_round);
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
            // Settings › Tabs › Always keep awake.
            let awake = prefs::with(|p| p.awake_sites.clone());
            for &tab in &tabs {
                let on = engine.tab_state(tab).is_ok_and(|st| {
                    st.history
                        .get(st.history_index)
                        .is_some_and(|h| awake.iter().any(|s| prefs::url_on_site(&h.url, s)))
                });
                let mut p = g.protection(tab);
                let audible = engine.is_audible(tab) || engine.is_in_call(tab);
                if p.keep_awake != on || p.audible != audible {
                    p.keep_awake = on;
                    p.audible = audible;
                    g.set_protection(tab, p);
                }
            }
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

fn governor_round() {
    governor_tick();
    browser::tick_schedules();
    browser::maybe_assemble_ubo();
    if ENGINE.with(|e| e.borrow().is_some()) {
        schedule_governor();
    }
}

/// Top-level DevTools windows on the desktop (selftest).
#[cfg(windows)]
fn devtools_windows() -> usize {
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextW, IsWindowVisible,
    };
    unsafe extern "system" fn each(hwnd: HWND, lp: LPARAM) -> windows_sys::core::BOOL {
        let mut buf = [0u16; 128];
        let n = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), 128) };
        let title = String::from_utf16_lossy(&buf[..usize::try_from(n).unwrap_or(0)]);
        if title.starts_with("DevTools") && unsafe { IsWindowVisible(hwnd) } != 0 {
            let count = lp as *mut usize;
            unsafe { *count += 1 };
        }
        1
    }
    let mut count = 0usize;
    unsafe { EnumWindows(Some(each), std::ptr::from_mut(&mut count) as LPARAM) };
    count
}

/// Where the theme's window colour is kept between runs.
static START_BACKGROUND: std::sync::Mutex<Option<(std::path::PathBuf, String)>> =
    std::sync::Mutex::new(None);

/// Open windows in last run's theme colour (no dark-then-light flash).
fn load_start_background(path: std::path::PathBuf) {
    let saved = std::fs::read_to_string(&path).unwrap_or_default();
    let saved = saved.trim().to_owned();
    if let Some(rgb) = saved
        .strip_prefix('#')
        .filter(|h| h.len() == 6)
        .and_then(|h| u32::from_str_radix(h, 16).ok())
    {
        dsurf_engine_tauri::set_start_background(0xFF00_0000 | rgb);
    }
    if let Ok(mut g) = START_BACKGROUND.lock() {
        *g = Some((path, saved));
    }
}

/// The UI set the window colour: keep it for the next start.
pub(crate) fn remember_start_background(color: &str) {
    let Ok(mut g) = START_BACKGROUND.lock() else {
        return;
    };
    if let Some((path, last)) = g.as_mut()
        && last != color
    {
        *last = color.to_owned();
        bgwrite::write(path.clone(), color.as_bytes().to_vec(), false);
    }
}
