//! dsurf's engine on Tauri 2 and the system web view: WebView2 (Edge's
//! Chromium) on Windows, WebKitGTK on Linux.
//!
//! One frameless window per dsurf window. Every piece is a child web view
//! placed by [`WebEngine::relayout`]: the sidebar (dsurf's UI), the page of
//! each tab, the command bar, the right dock, the top bar, split handles and
//! Glance previews. Pages are untrusted and get no IPC; dsurf's own views
//! talk to the browser through the `dsurf` scheme (see [`ui_host`]).
//!
//! Threading: every method runs on the main (UI) thread. Web view callbacks
//! arrive there too; work that must not run inside them (creating a web
//! view, the app's own pump) goes through [`post_ui`].

pub mod test_hosts;
pub mod ui_host;
#[cfg(windows)]
mod win;

#[cfg(windows)]
use window_vibrancy::{apply_mica, clear_mica};

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use dsurf_engine::{
    CallId, Capabilities, Engine, EngineError, EngineEvent, EventSink, HistoryEntry, Lifecycle,
    ProfileId, ProfileSpec, ProfileStorage, RequestFilter, Result, SandboxStatus, TabId,
    TabOptions, TabState, WindowId, validate_history, validate_url,
};
use serde_json::{Value, json};
use tauri::webview::{DownloadEvent, PageLoadEvent, WebviewBuilder};
use tauri::window::{Color, WindowBuilder};
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, Url, WebviewUrl, Wry};

pub use ui_host::{UiCommand, UiConfig, UiFiles, query_param, ui_origin, ui_url};

/// A key press, for [`Accelerators`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyPress {
    /// Windows virtual key code (used on every platform).
    pub key_code: i32,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    /// Command key on macOS.
    pub meta: bool,
}

/// Maps a key press to a shell command name, or `None` to let the page
/// have it. Called for every accelerator key, so keep it cheap.
pub type Accelerators = Arc<dyn Fn(KeyPress) -> Option<String> + Send + Sync>;

/// Extra early document script per main-frame navigation (URL → source).
pub type PageHook = Arc<dyn Fn(&str) -> String + Send + Sync>;

/// Construction options for [`WebEngine`].
#[derive(Clone)]
pub struct EngineConfig {
    /// Profiles live in `<root>/<dir_name>`.
    pub root_cache_path: PathBuf,
    /// Leave the app when the last window closes (interactive mode).
    pub quit_when_last_window_closes: bool,
    /// Serve `https://{a,b,c,d}.test/` offline (selftest only).
    pub serve_test_hosts: bool,
    /// Network request filter (dsurf Shields).
    pub request_filter: Option<Arc<dyn RequestFilter>>,
    /// dsurf's own UI (sidebar) in every window.
    pub ui: Option<UiConfig>,
    /// Browser keyboard shortcuts, reported as [`EngineEvent::Accelerator`].
    pub accelerators: Option<Accelerators>,
    /// Where downloads are saved (`None`: downloads are refused).
    pub download_dir: Option<PathBuf>,
    /// Early document script per main-frame navigation. When set it
    /// replaces the built-in Alt+click Glance hook.
    pub page_hook: Option<PageHook>,
    /// Looks at every main-frame load before it is sent (see [`NavCheck`]).
    pub nav_guard: Option<NavGuard>,
}

/// What [`EngineConfig::nav_guard`] says about a load.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NavCheck {
    Go,
    /// Load this secure address first; if the site cannot be reached that
    /// way the load is held with the reason `http`.
    Secure(String),
    /// Do not load it: [`EngineEvent::NavigationHeld`] with this reason.
    Hold(String),
}

/// Called on the UI thread; it must not call back into the engine.
pub type NavGuard = Arc<dyn Fn(&str) -> NavCheck + Send + Sync>;

impl std::fmt::Debug for EngineConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EngineConfig")
            .field("root_cache_path", &self.root_cache_path)
            .field("request_filter", &self.request_filter.is_some())
            .field("ui", &self.ui.is_some())
            .finish_non_exhaustive()
    }
}

/// Gap around the page card and between split panes, in DIP.
const CARD_INSET: f64 = 6.0;
/// Window colour behind the cards (until the UI sets its theme's).
const UI_BACKGROUND: u32 = 0xFF_16_16_1C;
/// The colour new windows start with: the theme's from the last run, so a
/// light theme does not open dark and then flash light.
static START_BACKGROUND: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(UI_BACKGROUND);

/// Set the colour windows start with (before the UI sets its theme's).
pub fn set_start_background(argb: u32) {
    START_BACKGROUND.store(argb | 0xFF_00_00_00, Ordering::Relaxed);
}

fn start_background() -> u32 {
    START_BACKGROUND.load(Ordering::Relaxed)
}
/// Popup target name the Glance hook uses; such popups become previews.
#[cfg_attr(not(windows), allow(dead_code))]
const GLANCE_TARGET: &str = "_dsurf_glance";
/// Alt+click on a link opens it in Glance (a floating preview).
#[cfg_attr(not(windows), allow(dead_code))]
const GLANCE_HOOK: &str = "addEventListener('click', e => { if (!e.altKey || e.button !== 0 || e.defaultPrevented) return; \
const a = e.target.closest && e.target.closest('a[href]'); if (!a || !/^https?:/.test(a.href)) return; \
e.preventDefault(); e.stopImmediatePropagation(); window.open(a.href, '_dsurf_glance'); }, true);";
/// Page right-click menu additions (see the `ctx` page message).
#[cfg_attr(not(windows), allow(dead_code))]
const LINK_MENU: [(&str, &str); 4] = [
    ("Copy clean link", "copy_clean_link"),
    ("Open link in split view", "open_link_split"),
    ("Open link in Glance", "open_link_glance"),
    ("Open link in little window", "open_link_little"),
];
#[cfg_attr(not(windows), allow(dead_code))]
const PAGE_MENU: [(&str, &str); 1] = [("Translate page", "translate_page")];
/// Whether the page menu offers what needs an AI model (translating).
#[cfg_attr(not(windows), allow(dead_code))]
static AI_MENU: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Show or hide the AI entries of the page menu.
pub fn set_ai_menu(on: bool) {
    AI_MENU.store(on, Ordering::Relaxed);
}
/// Smallest split pane, in DIP.
const MIN_PANE: f64 = 160.0;
/// Command bar size.
const FLOAT_WIDTH: f64 = 720.0;
/// How long a tab stays hidden before WebView2 trims its memory. Trimmed
/// views drop their drawn page and must paint again when shown, so tabs
/// you go back and forth between stay as they are for a while.
#[cfg(windows)]
const MEMORY_LOW_AFTER_MS: u64 = 5 * 60 * 1000;
const FLOAT_TOP: f64 = 72.0;
const FLOAT_HEIGHT: i32 = 460;
const SIDEBAR_GLIDE_MS: f64 = 220.0;

// ---------------------------------------------------------------- runtime

static APP: OnceLock<AppHandle> = OnceLock::new();
static POSTER: OnceLock<Mutex<std::sync::mpsc::Sender<Posted>>> = OnceLock::new();
/// The engine's shared state, for the scheme handler.
static SHARED: OnceLock<Mutex<std::sync::Weak<Shared>>> = OnceLock::new();

type Job = Box<dyn FnOnce() + Send>;
struct Posted {
    due: std::time::Instant,
    job: Job,
}

thread_local! {
    /// The app, while the selftest pumps it by hand.
    static PUMPED: std::cell::RefCell<Option<tauri::App>> = const { std::cell::RefCell::new(None) };
}

/// The Tauri builder with dsurf's scheme registered. Build it, then call
/// [`init`] with the app's handle before creating the engine.
pub fn builder() -> tauri::Builder<Wry> {
    tauri::Builder::default().register_asynchronous_uri_scheme_protocol(
        ui_host::SCHEME,
        |ctx, request, responder| {
            let label = ctx.webview_label().to_owned();
            let url = request.uri().to_string();
            // Answer off the web view's callback: the command handler may
            // post work, never re-enter the engine here.
            let shared = SHARED
                .get()
                .and_then(|s| s.lock().ok().and_then(|w| w.upgrade()));
            let trusted = shared.as_ref().is_some_and(|s| s.trusted_label(&label));
            let ui = shared.as_ref().and_then(|s| s.config.ui.clone());
            let (status, body, mime) = ui_host::respond(ui.as_ref(), &url, request.body(), trusted);
            let mut b = tauri::http::Response::builder()
                .status(status)
                .header("Content-Type", mime);
            for (k, v) in ui_host::HEADERS {
                b = b.header(k, v);
            }
            responder.respond(b.body(body).unwrap_or_default());
        },
    )
}

/// Install the app handle (once, before [`WebEngine::new`]).
pub fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
    let (tx, rx) = std::sync::mpsc::channel::<Posted>();
    let _ = POSTER.set(Mutex::new(tx));
    let app = app.clone();
    // One thread hands jobs to the event loop, in due order. Posting from
    // the loop's own thread would run the job at once (inside whatever
    // callback is running), which is what this avoids.
    std::thread::Builder::new()
        .name("dsurf-post".into())
        .spawn(move || {
            let mut waiting: Vec<Posted> = Vec::new();
            loop {
                let next = waiting.iter().map(|p| p.due).min();
                let timeout = next.map_or(std::time::Duration::from_secs(3600), |d| {
                    d.saturating_duration_since(std::time::Instant::now())
                });
                match rx.recv_timeout(timeout) {
                    Ok(p) => waiting.push(p),
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
                }
                let now = std::time::Instant::now();
                let (due, later): (Vec<_>, Vec<_>) = waiting.drain(..).partition(|p| p.due <= now);
                waiting = later;
                for p in due {
                    let _ = app.run_on_main_thread(p.job);
                }
            }
        })
        .expect("post thread");
}

/// Run `f` on the UI thread soon (never inside the current callback).
pub fn post_ui(f: impl FnOnce() + Send + 'static) {
    post_ui_delayed(0, f);
}

/// Run `f` on the UI thread after `ms` milliseconds.
/// Time spent in the network request filter (count, total µs, worst µs);
/// read and reset by [`take_filter_stats`] (profiling).
pub(crate) static FILTER_STATS: std::sync::Mutex<(u64, u64, u64)> =
    std::sync::Mutex::new((0, 0, 0));

/// Request-filter time since the last call: (requests, total µs, worst µs).
pub fn take_filter_stats() -> (u64, u64, u64) {
    FILTER_STATS
        .lock()
        .map(|mut s| std::mem::take(&mut *s))
        .unwrap_or_default()
}

pub fn post_ui_delayed(ms: u64, f: impl FnOnce() + Send + 'static) {
    if let Some(tx) = POSTER.get() {
        let _ = tx.lock().expect("poster").send(Posted {
            due: std::time::Instant::now() + std::time::Duration::from_millis(ms),
            job: Box::new(f),
        });
    }
}

/// Leave the app.
pub fn quit() {
    if let Some(app) = APP.get() {
        app.exit(0);
    }
}

/// Hand the app to [`pump`] (selftest: the test drives the event loop).
pub fn set_pumped(app: tauri::App) {
    PUMPED.with(|p| *p.borrow_mut() = Some(app));
}

/// Run one turn of the event loop (selftest, after [`set_pumped`]).
#[allow(deprecated)]
pub fn pump() {
    PUMPED.with(|p| {
        if let Ok(mut p) = p.try_borrow_mut()
            && let Some(app) = p.as_mut()
        {
            app.run_iteration(|_, _| {});
        }
    });
}

/// The system web view's version, e.g. "WebView2 143.0.3650.75".
pub fn engine_version() -> String {
    #[cfg(windows)]
    {
        win::runtime_version().map_or_else(|| "WebView2".into(), |v| format!("WebView2 {v}"))
    }
    #[cfg(not(windows))]
    {
        "WebKitGTK".into()
    }
}

/// Background tabs WebView2 has suspended (paused) so far.
static SUSPENDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// How many times a paused tab was suspended by WebView2 (self-test).
pub fn suspend_count() -> u64 {
    SUSPENDS.load(std::sync::atomic::Ordering::Relaxed)
}

/// Settings › Tabs › tab sleep is off: hidden pages keep their full speed
/// and memory.
static KEEP_RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Hidden pages keep full speed (`true`, the default) or Chromium may slow
/// their timers to one a minute and dsurf trims their memory. The speed
/// part is fixed once the first page view exists.
pub fn set_keep_running(on: bool) {
    KEEP_RUNNING.store(on, std::sync::atomic::Ordering::Relaxed);
}

fn keep_running() -> bool {
    KEEP_RUNNING.load(std::sync::atomic::Ordering::Relaxed)
}

/// Chromium switches of page views: wry's defaults (setting any replaces
/// them), and with tab sleep off none of the background slowdowns, which
/// made meetings and chats in a hidden tab go quiet. Read once: views that
/// share a data folder must all have the same switches.
fn page_browser_args() -> &'static str {
    static ARGS: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();
    ARGS.get_or_init(|| {
        if keep_running() {
            "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection \
             --autoplay-policy=no-user-gesture-required \
             --disable-background-timer-throttling \
             --disable-renderer-backgrounding \
             --disable-backgrounding-occluded-windows"
        } else {
            "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection \
             --autoplay-policy=no-user-gesture-required"
        }
    })
}

static POPUPS_HANDED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// How many page popups opened in a dsurf page view (self-test).
pub fn popups_handed() -> u64 {
    POPUPS_HANDED.load(std::sync::atomic::Ordering::Relaxed)
}

#[allow(dead_code)]
fn trace(msg: &str) {
    if std::env::var_os("DSURF_TRACE").is_some() {
        use std::io::Write as _;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(std::env::temp_dir().join("dsurf-trace.log"))
        {
            let ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() % 1_000_000);
            let _ = writeln!(f, "{ms} {msg}");
        }
    }
}

// ---------------------------------------------------------------- state

/// Shared engine state.
/// A right-click menu waiting for its page: where, size, fill script.
type PendingMenu = (Option<(TabId, i32, i32)>, f64, f64, String);

struct Shared {
    app: AppHandle,
    config: EngineConfig,
    state: Mutex<State>,
    sink: Mutex<Option<EventSink>>,
    queued: Mutex<VecDeque<EngineEvent>>,
    flushing: AtomicBool,
    download_dir: Mutex<Option<PathBuf>>,
    hide_next_window: AtomicBool,
    /// Windows 11 Mica behind the sidebar and window frame.
    glass: AtomicBool,
    /// Right-click menus asked for before their window's page had loaded.
    menu_pending: Mutex<HashMap<WindowId, PendingMenu>>,
    /// Windows whose right-click menu page has loaded.
    menu_loaded: Mutex<HashSet<WindowId>>,
    /// Memory of each page tab (bytes): its renderer's private working
    /// set, split between the tabs that share the renderer.
    tab_mem: Mutex<HashMap<TabId, u64>>,
    /// Tab → its page process and how many tabs share it.
    #[cfg_attr(not(windows), allow(dead_code))]
    tab_pid: Mutex<HashMap<TabId, (u32, u64)>>,
    /// Process → (processor time, when) at the last look.
    #[cfg_attr(not(windows), allow(dead_code))]
    cpu_seen: Mutex<HashMap<u32, (u64, std::time::Instant)>>,
    download_sort: Mutex<String>,
}

#[derive(Default)]
struct State {
    next_id: u64,
    profiles: HashMap<ProfileId, ProfileRec>,
    windows: BTreeMap<WindowId, WinRec>,
    tabs: BTreeMap<TabId, TabRec>,
    devtools_event_tabs: HashSet<TabId>,
    /// Running downloads: id → (tab, url).
    downloads: HashMap<u32, (Option<TabId>, String)>,
    next_download: u32,
    /// Sidebar glides in progress: window → (generation, target width).
    glides: HashMap<WindowId, (u64, i32)>,
    /// A ready page view per window and profile: (label, its binding).
    /// Spare views made ahead: (window, profile, dsurf's own page?).
    spares: HashMap<(WindowId, ProfileId, bool), (String, ViewBind)>,
    /// The dsurf page a window's spare for dsurf pages loads ahead of time
    /// (see [`WebEngine::prepare_page`]).
    ahead: HashMap<WindowId, String>,
    /// What a spare already shows: view label → (address, loaded).
    ahead_views: HashMap<String, (String, bool)>,
    /// When a page last started loading (any tab): spares are let go once
    /// browsing has been quiet for [`SPARE_QUIET_MS`].
    last_browse: Option<std::time::Instant>,
    /// Tabs made as a page's popup window, not yet handed over.
    popups: HashMap<TabId, u64>,
}

/// The tab (and its generation) a page view's events belong to; `None`
/// for a spare view no tab took yet.
type ViewBind = Arc<Mutex<Option<(TabId, u64)>>>;

fn bound_to(bind: &ViewBind) -> Option<(TabId, u64)> {
    *bind.lock().unwrap_or_else(|e| e.into_inner())
}

/// Dock pages kept in a view of their own (`{label}-dock-hub`), loaded
/// once and then only shown and hidden; every other page shares
/// `{label}-dock`.
fn dock_label(label: &str, page: &str) -> String {
    if page == "hub.html" {
        format!("{label}-dock-hub")
    } else {
        format!("{label}-dock")
    }
}

/// How long dsurf's own hidden views wait before they use less memory.
const UI_REST_MS: u64 = 15_000;

thread_local! {
    /// Labels of dsurf's own views told to use less memory.
    static RESTING: std::cell::RefCell<HashSet<String>> = std::cell::RefCell::default();
}

/// A message box, for when there is no dsurf window to say it in.
pub fn fatal_box(text: &str) {
    #[cfg(windows)]
    win::message_box(text);
    #[cfg(not(windows))]
    eprintln!("{text}");
}

/// Into dsurf's log (stderr, and the file `DSURF_LOG_FILE` names).
fn note(msg: &str) {
    eprintln!("{msg}");
    if let Some(path) = std::env::var_os("DSURF_LOG_FILE")
        && let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
    {
        use std::io::Write;
        let _ = writeln!(f, "{msg}");
    }
}

/// Make a web view, trying again for a moment when that fails: right after a
/// crash (or an update that restarts dsurf) the old WebView2 processes may
/// still be going away, and WebView2 then refuses new views. Without this
/// dsurf quit at once, or showed an empty tab.
fn insist<T, E: std::fmt::Display>(
    what: &str,
    root: &std::path::Path,
    mut make: impl FnMut() -> std::result::Result<T, E>,
) -> std::result::Result<T, E> {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let starting = START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_secs()
        < 20;
    // Up to ~8 s while starting; later a short wait only (the UI waits too).
    let tries = if starting { 12 } else { 2 };
    let mut n = 1;
    loop {
        match make() {
            Err(e) if n < tries => {
                note(&format!("dsurf: no {what} yet (try {n}): {e}"));
                // One of them can stay for good and lock the data folder.
                #[cfg(windows)]
                if starting && n >= 3 {
                    let ended = win::end_leftovers(root);
                    if ended > 0 {
                        note(&format!(
                            "dsurf: ended {ended} left-over web view processes"
                        ));
                    }
                }
                #[cfg(not(windows))]
                let _ = root;
                std::thread::sleep(std::time::Duration::from_millis((n * 100).min(1000)));
                n += 1;
            }
            Err(e) => {
                note(&format!("dsurf: could not make the {what}: {e}"));
                return Err(e);
            }
            made => return made,
        }
    }
}

/// Both dock views' labels.
fn dock_labels(label: &str) -> [String; 2] {
    [format!("{label}-dock"), format!("{label}-dock-hub")]
}

/// How long after a tab gets its view the next spare is made.
const SPARE_DELAY_MS: u64 = 1500;
/// A spare no tab took is let go once no page has started loading for
/// this long (it holds a renderer process); the next new tab makes one.
const SPARE_QUIET_MS: u64 = 3 * 60 * 1000;

/// No input for this long (ms) counts as idle for making a spare.
#[cfg(windows)]
const SPARE_IDLE_MS: u32 = 900;

struct ProfileRec {
    spec: ProfileSpec,
    /// Web view data folder (`None`: in memory).
    data_dir: Option<PathBuf>,
}

struct WinRec {
    profile: ProfileId,
    label: String,
    tabs: Vec<TabId>,
    /// Order of the tab views (split panes left to right).
    order: Vec<TabId>,
    sidebar_width: i32,
    sidebar_visible: bool,
    sidebar_right: bool,
    sidebar_overlay: bool,
    float_created: bool,
    float_visible: bool,
    /// When the float bar was last shown.
    float_shown: Option<std::time::Instant>,
    float_height: i32,
    /// Right dock: page and width (≤ 0: fills the content area).
    dock: Option<(String, i32)>,
    dock_visible: bool,
    /// Page loaded in the main dock view (the hub has its own view, so
    /// switching between it and the agent panel does not reload either).
    dock_main_page: Option<String>,
    topbar: Option<(String, i32)>,
    topbar_visible: bool,
    /// How far the top strip is pulled down over the page (0 to 1), where
    /// it is going, and which glide is moving it.
    topbar_drop: f64,
    topbar_goal: f64,
    topbar_glide: u64,
    /// Split grid (2×2) tabs, when shown.
    grid: Vec<TabId>,
    split_stacked: bool,
    /// Split pane sizes (weights) for the panes in `split_key`.
    split_flex: Vec<f64>,
    split_key: Vec<TabId>,
    splitters: usize,
    background: u32,
    hidden: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pending {
    None,
    /// We asked for a new URL (the entry is already pushed).
    Load,
    /// We went back/forward inside the live view.
    Traverse,
}

struct TabRec {
    window: WindowId,
    profile: ProfileId,
    ui: bool,
    lite_mode: bool,
    overlay: bool,
    lifecycle: Lifecycle,
    /// The view is shown (lifecycle aside: opening a tab hides its siblings).
    visible: bool,
    /// Label of the tab's current view (a taken spare has its own).
    view_label: Option<String>,
    /// WebView2 was asked to keep this view's memory low.
    #[cfg_attr(not(windows), allow(dead_code))]
    memory_low: bool,
    /// WebView2 says the page (frames, calls and Web Audio too) is playing
    /// sound.
    audible: bool,
    /// The page last said it is in a call, or uses the microphone or camera.
    in_call: Option<std::time::Instant>,
    /// When the tab was last hidden (None while shown).
    #[cfg_attr(not(windows), allow(dead_code))]
    hidden_at: Option<std::time::Instant>,
    /// Bumped whenever the web view is replaced.
    generation: u64,
    live: bool,
    history: Vec<HistoryEntry>,
    index: usize,
    /// `history[live_offset..=live_end]` are in the live view's own
    /// back/forward list; others load by URL.
    live_offset: usize,
    live_end: usize,
    pending: Pending,
    blocked_requests: u64,
    muted: bool,
    zoom: f64,
    /// Identifier of the early document script (scriptlets and hooks).
    doc_script: Option<String>,
    /// Source of that script; it is replaced only when this changes.
    doc_source: String,
}

/// A page in a call says so every 20 s; past this it no longer counts (a
/// frame that went away cannot say the call ended).
const CALL_STALE_SECS: u64 = 70;

impl TabRec {
    fn calling(&self) -> bool {
        self.in_call
            .is_some_and(|at| at.elapsed().as_secs() < CALL_STALE_SECS)
    }
}

impl TabRec {
    fn label(&self, tab: TabId) -> String {
        self.view_label
            .clone()
            .unwrap_or_else(|| format!("t{}-{}", tab.0, self.generation))
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        lock(&self.state)
    }

    /// Views allowed to use the `dsurf` scheme: dsurf's own (labels start
    /// with `w`) and tabs showing a dsurf page.
    fn trusted_label(&self, label: &str) -> bool {
        if label.starts_with('w') {
            return true;
        }
        let st = self.state();
        st.tabs.iter().any(|(id, t)| t.ui && t.label(*id) == label)
            // dsurf's own page, loaded ahead of its tab.
            || st.ahead_views.contains_key(label)
    }

    fn emit(&self, event: EngineEvent) {
        self.emit_all(vec![event]);
    }

    fn emit_all(&self, events: Vec<EngineEvent>) {
        lock(&self.queued).extend(events);
        self.flush();
    }

    /// Hand queued events to the sink. Never re-entered.
    fn flush(&self) {
        if self.flushing.swap(true, Ordering::SeqCst) {
            return;
        }
        loop {
            let next = lock(&self.queued).pop_front();
            let Some(event) = next else { break };
            let mut sink = lock(&self.sink);
            match sink.as_mut() {
                Some(sink) => sink(event),
                None => {
                    lock(&self.queued).push_front(event);
                    break;
                }
            }
        }
        self.flushing.store(false, Ordering::SeqCst);
    }

    /// The tab's view is still the one `generation` names.
    fn is_current(&self, tab: TabId, generation: u64) -> bool {
        self.state()
            .tabs
            .get(&tab)
            .is_some_and(|t| t.generation == generation && t.live)
    }

    /// A page committed a URL: history bookkeeping and the event.
    /// A page arrived for the tab's last load.
    #[cfg(windows)]
    fn is_committed(&self, tab: TabId, generation: u64) -> bool {
        self.state()
            .tabs
            .get(&tab)
            .is_some_and(|t| t.generation == generation && t.pending == Pending::None)
    }

    /// A load was held back while the view shows `shown`: the history goes
    /// back to that page.
    #[cfg(windows)]
    fn held(&self, tab: TabId, generation: u64, shown: &str) {
        let mut st = self.state();
        let Some(t) = st.tabs.get_mut(&tab).filter(|t| t.generation == generation) else {
            return;
        };
        if t.pending == Pending::None || shown.is_empty() || shown == "about:blank" {
            return;
        }
        if let Some(i) = t.history[..=t.index].iter().rposition(|e| e.url == shown) {
            if t.pending == Pending::Load && i < t.index {
                t.history.truncate(t.index);
                t.live_end = i;
            }
            t.index = i;
        }
        t.pending = Pending::None;
    }

    fn on_commit(&self, tab: TabId, generation: u64, url: &str) {
        if url.is_empty() {
            return;
        }
        // The blank page every view starts on is not a commit, unless it
        // is what the tab asked for.
        if url == "about:blank"
            && self
                .state()
                .tabs
                .get(&tab)
                .is_none_or(|t| t.history.get(t.index).is_none_or(|e| e.url != url))
        {
            return;
        }
        {
            let mut st = self.state();
            let Some(t) = st.tabs.get_mut(&tab) else {
                return;
            };
            if t.generation != generation {
                return;
            }
            match t.pending {
                Pending::Load | Pending::Traverse => {
                    // Our own navigation (or a redirect of it).
                    if let Some(e) = t.history.get_mut(t.index) {
                        e.url = url.to_owned();
                    }
                }
                Pending::None => {
                    let same = t.history.get(t.index).is_some_and(|e| e.url == url);
                    let back = t.index > t.live_offset
                        && t.history.get(t.index - 1).is_some_and(|e| e.url == url);
                    let fwd = t.history.get(t.index + 1).is_some_and(|e| e.url == url);
                    if back {
                        t.index -= 1;
                    } else if fwd {
                        t.index += 1;
                    } else if !same {
                        t.history.truncate(t.index + 1);
                        t.history.push(HistoryEntry {
                            url: url.to_owned(),
                            title: String::new(),
                        });
                        t.index = t.history.len() - 1;
                        t.live_end = t.index;
                    }
                }
            }
            t.pending = Pending::None;
        }
        self.emit(EngineEvent::NavigationCommitted {
            tab,
            url: url.to_owned(),
        });
    }

    fn on_title(&self, tab: TabId, generation: u64, title: String) {
        {
            let mut st = self.state();
            let Some(t) = st.tabs.get_mut(&tab) else {
                return;
            };
            if t.generation != generation {
                return;
            }
            let i = t.index;
            if let Some(e) = t.history.get_mut(i) {
                e.title.clone_from(&title);
            }
        }
        self.emit(EngineEvent::TitleChanged { tab, title });
    }

    /// Early document script for a main-frame load of `url`.
    #[cfg_attr(not(windows), allow(dead_code))]
    fn doc_script_for(&self, url: &str) -> String {
        let mut source = String::new();
        if let Some(hook) = &self.config.page_hook {
            source.push_str(&hook(url));
            source.push('\n');
        } else if self.config.ui.is_some() {
            source.push_str(GLANCE_HOOK);
            source.push('\n');
        }
        if let Some(filter) = &self.config.request_filter
            && let Some(script) = filter.page_script(url)
        {
            source.push_str(&script);
        }
        source
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    fn accelerator(&self, window: WindowId, press: KeyPress) -> bool {
        let Some(map) = &self.config.accelerators else {
            return false;
        };
        let Some(command) = map(press) else {
            return false;
        };
        self.emit(EngineEvent::Accelerator { window, command });
        true
    }
}

// ---------------------------------------------------------------- engine

/// The engine. Cheap to clone; clones share state.
#[derive(Clone)]
pub struct WebEngine {
    shared: Arc<Shared>,
}

impl std::fmt::Debug for WebEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WebEngine").finish_non_exhaustive()
    }
}

/// A rectangle in logical pixels (DIP), window coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

impl Rect {
    /// Move `view` here, unless it is already here.
    fn place(self, view: &tauri::Webview) {
        let label = view.label();
        let same = PLACED.with(|p| p.borrow().get(label).is_some_and(|(r, _)| *r == Some(self)));
        if same {
            return;
        }
        // Only moved (a gliding strip): its page is not laid out again.
        let moved = PLACED.with(|p| {
            p.borrow()
                .get(label)
                .and_then(|(r, _)| *r)
                .is_some_and(|r| r.w == self.w && r.h == self.h)
        });
        timed("eng:place", || {
            let _ = view.set_position(LogicalPosition::new(self.x, self.y));
            if !moved {
                let _ = view.set_size(LogicalSize::new(self.w.max(1.0), self.h.max(1.0)));
            }
        });
        PLACED.with(|p| {
            p.borrow_mut()
                .entry(label.to_owned())
                .or_insert((None, None))
                .0 = Some(self)
        });
    }
}

/// The top strip pulled down: a bar with the strip itself as its lower edge.
pub const TOPBAR_FULL: f64 = 42.0;
const TOPBAR_GLIDE_MS: f64 = 200.0;

/// Where the top strip's view goes. `h` is what the page leaves free; a low
/// strip is the lower edge of a full bar that waits above the window.
fn topbar_rect(content: Rect, h: f64, drop: f64) -> Rect {
    let little = h > TOPBAR_FULL / 2.0;
    Rect {
        x: content.x,
        y: if little {
            0.0
        } else {
            (h - TOPBAR_FULL) * (1.0 - drop)
        },
        w: content.w,
        h: if little { h } else { TOPBAR_FULL },
    }
}

thread_local! {
    /// Where each view was last placed and whether it was last shown, so a
    /// layout pass only sends what changed. Every placement, show and hide
    /// goes to WebView2, and a layout pass touches every view of the window
    /// (hidden tabs too): repeating them made tab switches stutter.
    static PLACED: std::cell::RefCell<HashMap<String, Placed>> =
        std::cell::RefCell::new(HashMap::new());
}

/// Last rectangle and shown state sent for a view (`None` = not known).
type Placed = (Option<Rect>, Option<bool>);

/// Profiling hook: dsurf times engine steps through it (`DSURF_PROF`).
pub static PROF: OnceLock<fn(&'static str, std::time::Duration)> = OnceLock::new();

fn timed<T>(what: &'static str, f: impl FnOnce() -> T) -> T {
    let Some(sink) = PROF.get() else { return f() };
    let t = std::time::Instant::now();
    let r = f();
    sink(what, t.elapsed());
    r
}

/// Whether `view` was last shown (as far as [`PLACED`] knows).
fn is_shown(view: &tauri::Webview) -> bool {
    PLACED.with(|p| {
        p.borrow()
            .get(view.label())
            .is_some_and(|(_, v)| *v == Some(true))
    })
}

/// How long the tab we left stays (covered) before it is hidden.
const DEFERRED_HIDE_MS: u64 = 80;

thread_local! {
    /// Set while a layout pass must hide at once (the deferred pass).
    static NO_DEFERRED_HIDE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Windows waiting for a layout pass inside `batch_layout`.
    static LAYOUT_BATCH: std::cell::RefCell<Option<Vec<WindowId>>> =
        const { std::cell::RefCell::new(None) };
}

/// Forget what [`PLACED`] knows (a view was made, or the scale changed).
fn forget_placed() {
    PLACED.with(|p| p.borrow_mut().clear());
}

/// Show `view` unless it is shown already.
fn show_view(view: &tauri::Webview) {
    set_shown(view, true);
}

/// Hide `view` unless it is hidden already.
fn hide_view(view: &tauri::Webview) {
    set_shown(view, false);
}

fn set_shown(view: &tauri::Webview, shown: bool) {
    let label = view.label();
    let same = PLACED.with(|p| {
        p.borrow()
            .get(label)
            .is_some_and(|(_, v)| *v == Some(shown))
    });
    if same {
        return;
    }
    let _ = if shown {
        timed("eng:show", || view.show())
    } else {
        timed("eng:hide", || view.hide())
    };
    PLACED.with(|p| {
        p.borrow_mut()
            .entry(label.to_owned())
            .or_insert((None, None))
            .1 = Some(shown)
    });
}

/// `add_child` that forgets cached placements first (a new view starts at
/// 1×1, maybe under a label used before).
trait AddChildFresh {
    fn add_child_fresh<P: Into<tauri::Position>, S: Into<tauri::Size>>(
        &self,
        builder: tauri::webview::WebviewBuilder<tauri::Wry>,
        position: P,
        size: S,
    ) -> tauri::Result<tauri::Webview>;
}

impl AddChildFresh for tauri::Window {
    fn add_child_fresh<P: Into<tauri::Position>, S: Into<tauri::Size>>(
        &self,
        builder: tauri::webview::WebviewBuilder<tauri::Wry>,
        position: P,
        size: S,
    ) -> tauri::Result<tauri::Webview> {
        forget_placed();
        timed("eng:add_child", || self.add_child(builder, position, size))
    }
}

impl WebEngine {
    /// Create the engine. Call [`init`] first.
    pub fn new(config: EngineConfig) -> Self {
        started_at();
        let app = APP.get().expect("dsurf_engine_tauri::init first").clone();
        let download_dir = config.download_dir.clone();
        let shared = Arc::new(Shared {
            app,
            config,
            state: Mutex::new(State::default()),
            sink: Mutex::new(None),
            queued: Mutex::new(VecDeque::new()),
            flushing: AtomicBool::new(false),
            download_dir: Mutex::new(download_dir),
            hide_next_window: AtomicBool::new(false),
            glass: AtomicBool::new(false),
            menu_pending: Mutex::new(HashMap::new()),
            menu_loaded: Mutex::new(HashSet::new()),
            tab_mem: Mutex::new(HashMap::new()),
            tab_pid: Mutex::new(HashMap::new()),
            cpu_seen: Mutex::new(HashMap::new()),
            download_sort: Mutex::new(String::new()),
        });
        // Memory per tab, read every 8 s (DSURF_TAB_MEMORY=0 turns it off).
        #[cfg(windows)]
        if !cfg!(test) && std::env::var_os("DSURF_TAB_MEMORY").is_none_or(|v| v != "0") {
            memory_loop(Arc::downgrade(&shared), 8000);
        }
        let weak = Arc::downgrade(&shared);
        match SHARED.get() {
            Some(s) => *lock(s) = weak,
            None => {
                let _ = SHARED.set(Mutex::new(weak));
            }
        }
        Self { shared }
    }

    fn next_id(&self) -> u64 {
        let mut st = self.shared.state();
        st.next_id += 1;
        st.next_id
    }

    fn app(&self) -> &AppHandle {
        &self.shared.app
    }

    fn native(&self, window: WindowId) -> Option<tauri::Window> {
        let label = self.shared.state().windows.get(&window)?.label.clone();
        self.app().get_window(&label)
    }

    fn view(&self, label: &str) -> Option<tauri::Webview> {
        self.app().get_webview(label)
    }

    fn tab_view(&self, tab: TabId) -> Option<tauri::Webview> {
        let label = {
            let st = self.shared.state();
            let t = st.tabs.get(&tab)?;
            if !t.live {
                return None;
            }
            t.label(tab)
        };
        self.view(&label)
    }

    /// Window size in DIP.
    fn window_size(&self, window: WindowId) -> (f64, f64) {
        let Some(native) = self.native(window) else {
            return (1280.0, 800.0);
        };
        let scale = native.scale_factor().unwrap_or(1.0);
        native.inner_size().map_or((1280.0, 800.0), |s| {
            (f64::from(s.width) / scale, f64::from(s.height) / scale)
        })
    }

    // ------------------------------------------------------------ layout

    /// The content area (right of the sidebar, left of the dock, below the
    /// top bar), before the card inset.
    fn content_rect(&self, window: WindowId) -> Rect {
        let (ww, wh) = self.window_size(window);
        let st = self.shared.state();
        let Some(w) = st.windows.get(&window) else {
            return Rect {
                x: 0.0,
                y: 0.0,
                w: ww,
                h: wh,
            };
        };
        let side = if self.shared.config.ui.is_none() || w.sidebar_overlay || !w.sidebar_visible {
            0.0
        } else {
            f64::from(w.sidebar_width.max(0))
        };
        let dock = match (&w.dock, w.dock_visible) {
            (Some((_, width)), true) if *width > 0 => f64::from(*width),
            _ => 0.0,
        };
        let top = match (&w.topbar, w.topbar_visible) {
            (Some((_, h)), true) => f64::from(*h),
            _ => 0.0,
        };
        let x = if w.sidebar_right { dock } else { side };
        Rect {
            x,
            y: top,
            w: (ww - side - dock).max(200.0),
            h: (wh - top).max(200.0),
        }
    }

    /// The page card(s) area: the content area minus the inset.
    fn card_rect(&self, window: WindowId) -> Rect {
        let c = self.content_rect(window);
        let inset = if self.shared.config.ui.is_some() {
            CARD_INSET
        } else {
            0.0
        };
        let (sidebar_right, has_side) = {
            let st = self.shared.state();
            st.windows.get(&window).map_or((false, false), |w| {
                (
                    w.sidebar_right,
                    w.sidebar_visible && !w.sidebar_overlay && w.sidebar_width > 0,
                )
            })
        };
        // No gap on the sidebar's side: the sidebar's own padding is it.
        let (left, right) = match (has_side, sidebar_right) {
            (true, false) => (0.0, inset),
            (true, true) => (inset, 0.0),
            _ => (inset, inset),
        };
        let top = {
            let st = self.shared.state();
            st.windows
                .get(&window)
                .is_some_and(|w| w.topbar_visible && w.topbar.is_some())
        };
        Rect {
            x: c.x + left,
            y: c.y + if top { 0.0 } else { inset },
            w: (c.w - left - right).max(100.0),
            h: (c.h - inset - if top { 0.0 } else { inset }).max(100.0),
        }
    }

    fn glance_rect(&self, window: WindowId) -> Rect {
        let c = self.content_rect(window);
        Rect {
            x: c.x + c.w * 0.06,
            y: c.h * 0.05,
            w: c.w * 0.88,
            h: c.h * 0.90,
        }
    }

    /// Visible split panes, in order.
    fn panes(&self, window: WindowId) -> Vec<TabId> {
        let st = self.shared.state();
        let Some(w) = st.windows.get(&window) else {
            return Vec::new();
        };
        if w.dock_visible && w.dock.as_ref().is_some_and(|(_, width)| *width <= 0) {
            return Vec::new();
        }
        let mut order: Vec<TabId> = w
            .order
            .iter()
            .copied()
            .filter(|t| w.tabs.contains(t))
            .collect();
        for t in &w.tabs {
            if !order.contains(t) {
                order.push(*t);
            }
        }
        order
            .into_iter()
            .filter(|t| {
                st.tabs.get(t).is_some_and(|r| {
                    r.live && r.visible && !r.overlay && r.lifecycle == Lifecycle::Active
                })
            })
            .collect()
    }

    /// Pane rectangles for `panes` in the card area.
    fn pane_rects(&self, window: WindowId, panes: &[TabId]) -> Vec<Rect> {
        let card = self.card_rect(window);
        let n = panes.len();
        if n == 0 {
            return Vec::new();
        }
        let (stacked, grid, flex) = {
            let mut st = self.shared.state();
            let Some(w) = st.windows.get_mut(&window) else {
                return Vec::new();
            };
            if w.split_key != panes {
                w.split_key = panes.to_vec();
                w.split_flex = vec![1.0; n];
            }
            let grid = n >= 3 && !w.grid.is_empty() && panes.iter().all(|t| w.grid.contains(t));
            (w.split_stacked, grid, w.split_flex.clone())
        };
        if grid {
            // Two rows: first half on top.
            let top = n.div_ceil(2);
            let row_h = (card.h - CARD_INSET) / 2.0;
            let mut out = Vec::new();
            for (row, count) in [(0usize, top), (1, n - top)] {
                let cw = (card.w - CARD_INSET * (count as f64 - 1.0)) / count as f64;
                for i in 0..count {
                    out.push(Rect {
                        x: card.x + (cw + CARD_INSET) * i as f64,
                        y: card.y + (row_h + CARD_INSET) * row as f64,
                        w: cw,
                        h: row_h,
                    });
                }
            }
            return out;
        }
        let total: f64 = flex.iter().sum::<f64>().max(0.001);
        let span = if stacked { card.h } else { card.w } - CARD_INSET * (n as f64 - 1.0);
        let mut at = if stacked { card.y } else { card.x };
        flex.iter()
            .map(|f| {
                let size = span * f / total;
                let r = if stacked {
                    Rect {
                        x: card.x,
                        y: at,
                        w: card.w,
                        h: size,
                    }
                } else {
                    Rect {
                        x: at,
                        y: card.y,
                        w: size,
                        h: card.h,
                    }
                };
                at += size + CARD_INSET;
                r
            })
            .collect()
    }

    /// Place every view of `window`.
    pub fn relayout(&self, window: WindowId) {
        // Inside `batch_layout`: once, at the end.
        let deferred = LAYOUT_BATCH.with(|b| {
            b.borrow_mut().as_mut().map(|w| {
                if !w.contains(&window) {
                    w.push(window);
                }
            })
        });
        if deferred.is_none() {
            timed("eng:relayout", || self.relayout_now(window));
        }
    }

    /// Run `f` with layout passes held back, then lay out each window it
    /// touched once (a tab switch changed several things, each of which
    /// laid the whole window out again).
    pub fn batch_layout<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let outer = LAYOUT_BATCH.with(|b| b.borrow().is_some());
        if outer {
            return f(self);
        }
        LAYOUT_BATCH.with(|b| *b.borrow_mut() = Some(Vec::new()));
        let r = f(self);
        let windows = LAYOUT_BATCH
            .with(|b| b.borrow_mut().take())
            .unwrap_or_default();
        for w in windows {
            timed("eng:relayout", || self.relayout_now(w));
        }
        r
    }

    fn relayout_now(&self, window: WindowId) {
        let Some(native) = self.native(window) else {
            return;
        };
        let (ww, wh) = self.window_size(window);
        // Placements are in logical pixels: a new scale moves everything.
        if let Ok(scale) = native.scale_factor() {
            thread_local!(static SCALE: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) });
            if SCALE.with(|s| s.replace(scale)) != scale {
                forget_placed();
            }
        }
        let (
            label,
            side_w,
            side_visible,
            right,
            overlay,
            float,
            float_h,
            dock,
            dock_vis,
            top,
            top_vis,
            top_drop,
            bg,
        ) = {
            let st = self.shared.state();
            let Some(w) = st.windows.get(&window) else {
                return;
            };
            (
                w.label.clone(),
                f64::from(w.sidebar_width.max(0)),
                w.sidebar_visible,
                w.sidebar_right,
                w.sidebar_overlay,
                w.float_visible,
                w.float_height,
                w.dock.clone(),
                w.dock_visible,
                w.topbar.clone(),
                w.topbar_visible,
                w.topbar_drop,
                w.background,
            )
        };
        apply_window_fill(&native, bg, self.shared.glass.load(Ordering::Relaxed));
        // Sidebar.
        if let Some(ui) = self.view(&format!("{label}-ui")) {
            if side_visible && side_w > 0.0 {
                Rect {
                    x: if right { ww - side_w } else { 0.0 },
                    y: 0.0,
                    w: side_w,
                    h: wh,
                }
                .place(&ui);
                show_view(&ui);
            } else {
                hide_view(&ui);
            }
        }
        let content = self.content_rect(window);
        // Top bar.
        if let Some(v) = self.view(&format!("{label}-top")) {
            match (&top, top_vis) {
                (Some((_, h)), true) => {
                    topbar_rect(content, f64::from(*h), top_drop).place(&v);
                    show_view(&v);
                }
                _ => {
                    hide_view(&v);
                }
            }
        }
        // Dock: the view for the shown page; the other one hides.
        for l in dock_labels(&label) {
            let Some(v) = self.view(&l) else { continue };
            match (&dock, dock_vis) {
                (Some((page, width)), true) if dock_label(&label, page) == l => {
                    let r = if *width <= 0 {
                        self.card_rect(window)
                    } else {
                        let width = f64::from(*width);
                        Rect {
                            x: if right { 0.0 } else { ww - width },
                            y: 0.0,
                            w: width,
                            h: wh,
                        }
                    };
                    r.place(&v);
                    show_view(&v);
                }
                _ => {
                    hide_view(&v);
                }
            }
        }
        // Pages.
        let panes = self.panes(window);
        let rects = self.pane_rects(window, &panes);
        let glance = self.glance_rect(window);
        let tabs: Vec<(TabId, bool)> = {
            let st = self.shared.state();
            st.windows.get(&window).map_or_else(Vec::new, |w| {
                w.tabs
                    .iter()
                    .filter_map(|t| st.tabs.get(t).filter(|r| r.live).map(|r| (*t, r.overlay)))
                    .collect()
            })
        };
        let mut glance_open = false;
        // One page fills the content area: the tab we leave can be hidden a
        // moment later, under the new one (hiding a web view waits on
        // WebView2; done at once it held up every tab switch).
        let can_defer = panes.len() == 1 && !NO_DEFERRED_HIDE.with(std::cell::Cell::get);
        let mut shown_now: Vec<tauri::Webview> = Vec::new();
        let mut late_hide = false;
        for (tab, is_overlay) in tabs {
            let Some(v) = self.tab_view(tab) else {
                continue;
            };
            if is_overlay {
                let visible = self
                    .shared
                    .state()
                    .tabs
                    .get(&tab)
                    .is_some_and(|t| t.visible && t.lifecycle == Lifecycle::Active);
                if visible {
                    glance.place(&v);
                    show_view(&v);
                    raise(&v);
                    glance_open = true;
                } else {
                    hide_view(&v);
                }
            } else if let Some(i) = panes.iter().position(|t| *t == tab) {
                rects[i].place(&v);
                if !is_shown(&v) {
                    shown_now.push(v.clone());
                }
                show_view(&v);
            } else if can_defer && is_shown(&v) {
                late_hide = true;
            } else {
                hide_view(&v);
            }
        }
        if late_hide {
            if shown_now.is_empty() {
                // Nothing new covers it: hide now.
                NO_DEFERRED_HIDE.with(|f| f.set(true));
                self.relayout_now(window);
                NO_DEFERRED_HIDE.with(|f| f.set(false));
                return;
            }
            for v in &shown_now {
                raise(v);
            }
            let shared = self.shared.clone();
            post_ui_delayed(DEFERRED_HIDE_MS, move || {
                let engine = WebEngine { shared };
                NO_DEFERRED_HIDE.with(|f| f.set(true));
                timed("eng:late_hide", || engine.relayout_now(window));
                NO_DEFERRED_HIDE.with(|f| f.set(false));
            });
        }
        // Split handles over the gaps (not under the command bar or Glance).
        let gaps = if float || glance_open || rects.len() < 2 {
            0
        } else {
            let st = self.shared.state();
            let grid = st.windows.get(&window).is_some_and(|w| w.grid.len() >= 3);
            if grid { 0 } else { rects.len() - 1 }
        };
        self.place_split_handles(window, &rects, gaps);
        // Compact sidebar floats over the page.
        if overlay && let Some(ui) = self.view(&format!("{label}-ui")) {
            raise(&ui);
        }
        // The strip, pulled down, lies over the page.
        if top_vis
            && top_drop > 0.0
            && let Some(v) = self.view(&format!("{label}-top"))
        {
            raise(&v);
        }
        // Command bar.
        let host = self.float_host(&label);
        if let Some(v) = self.view(&format!("{label}-float")) {
            if float {
                let width = content.w.min(FLOAT_WIDTH) - 32.0;
                let r = Rect {
                    x: content.x + (content.w - width) / 2.0,
                    y: FLOAT_TOP,
                    w: width,
                    h: f64::from(float_h),
                };
                if let Some(h) = &host {
                    // Its own window: placed in screen coordinates.
                    if let (Ok(pos), Ok(scale)) = (native.inner_position(), native.scale_factor()) {
                        timed("eng:float_place", || {
                            let _ = h.set_position(tauri::PhysicalPosition::new(
                                pos.x + (r.x * scale).round() as i32,
                                pos.y + (r.y * scale).round() as i32,
                            ));
                            let _ = h.set_size(LogicalSize::new(r.w, r.h));
                            let _ = v.set_position(LogicalPosition::new(0.0, 0.0));
                            let _ = v.set_size(LogicalSize::new(r.w, r.h));
                        });
                        show_view(&v);
                        // Shown once, then only cloaked and uncloaked:
                        // showing a glass window costs Windows ~20 ms.
                        timed("eng:float_window_show", || popup_show(h));
                    }
                } else {
                    r.place(&v);
                    show_view(&v);
                    raise(&v);
                }
            } else if let Some(h) = &host {
                popup_hide(h, &native);
            } else {
                Rect {
                    x: 0.0,
                    y: 0.0,
                    w: 1.0,
                    h: 1.0,
                }
                .place(&v);
                hide_view(&v);
            }
        }
    }

    fn place_split_handles(&self, window: WindowId, rects: &[Rect], gaps: usize) {
        let (label, have, stacked, bg) = {
            let st = self.shared.state();
            let Some(w) = st.windows.get(&window) else {
                return;
            };
            (w.label.clone(), w.splitters, w.split_stacked, w.background)
        };
        if self.shared.config.ui.is_none() {
            return;
        }
        if gaps > have {
            let Some(native) = self.native(window) else {
                return;
            };
            for i in have..gaps {
                let url = ui_url(window, &format!("splitter.html?i={i}"));
                let Ok(url) = Url::parse(&url) else { return };
                let b = ui_builder(&format!("{label}-sp{i}"), url, &self.shared, window, true);
                if native
                    .add_child_fresh(
                        b,
                        LogicalPosition::new(0.0, 0.0),
                        LogicalSize::new(1.0, 1.0),
                    )
                    .is_err()
                {
                    return;
                }
            }
            if let Some(w) = self.shared.state().windows.get_mut(&window) {
                w.splitters = gaps;
            }
        }
        let have = have.max(gaps);
        for i in 0..have {
            let Some(v) = self.view(&format!("{label}-sp{i}")) else {
                continue;
            };
            if i >= gaps {
                hide_view(&v);
                continue;
            }
            let (a, b) = (rects[i], rects[i + 1]);
            let r = if stacked {
                Rect {
                    x: a.x,
                    y: a.y + a.h - 2.0,
                    w: a.w,
                    h: (b.y - a.y - a.h).max(0.0) + 4.0,
                }
            } else {
                Rect {
                    x: a.x + a.w - 2.0,
                    y: a.y,
                    w: (b.x - a.x - a.w).max(0.0) + 4.0,
                    h: a.h,
                }
            };
            r.place(&v);
            show_view(&v);
            raise(&v);
            let _ = v.eval(format!(
                "window.dsurfSplit && dsurfSplit({}, '#{:06x}')",
                i32::from(stacked),
                bg & 0x00FF_FFFF
            ));
        }
    }

    // ------------------------------------------------------------ views

    fn create_window_views(&self, window: WindowId) -> Result<()> {
        let (label, hidden) = {
            let st = self.shared.state();
            let w = st
                .windows
                .get(&window)
                .ok_or(EngineError::UnknownWindow(window))?;
            (w.label.clone(), w.hidden)
        };
        let native = WindowBuilder::new(self.app(), &label)
            .title(dsurf_title())
            .inner_size(1280.0, 800.0)
            .min_inner_size(480.0, 360.0)
            .decorations(false)
            .transparent(true)
            .visible(!hidden);
        let native = timed("eng:window_build", || native.build())
            .map_err(|e| EngineError::Backend(format!("window: {e}")))?;
        apply_window_fill(
            &native,
            start_background(),
            self.shared.glass.load(Ordering::Relaxed),
        );
        #[cfg(windows)]
        if let Ok(hwnd) = native.hwnd() {
            win::hook_frame(hwnd, self.shared.clone(), window);
        }
        if let Some(ui) = &self.shared.config.ui {
            let url = Url::parse(&ui_url(window, "index.html"))
                .map_err(|e| EngineError::Backend(e.to_string()))?;
            // Transparent so the glass behind it shows; the page paints its
            // own opaque background when glass is off.
            // WebView2's own drop: links and images reach the page, files
            // come back with their paths (see win::attach_ui).
            timed("eng:sidebar_view", || {
                insist("sidebar", &self.shared.config.root_cache_path, || {
                    native.add_child_fresh(
                        ui_builder(
                            &format!("{label}-ui"),
                            url.clone(),
                            &self.shared,
                            window,
                            true,
                        )
                        .disable_drag_drop_handler(),
                        LogicalPosition::new(0.0, 0.0),
                        LogicalSize::new(f64::from(ui.width), 800.0),
                    )
                })
            })
            .map_err(|e| EngineError::Backend(format!("ui view: {e}")))?;
        }
        let shared = self.shared.clone();
        let frame = native.clone();
        let last_size = std::sync::Mutex::new(None);
        native.on_window_event(move |e| match e {
            tauri::WindowEvent::Resized(_)
            | tauri::WindowEvent::Moved(_)
            | tauri::WindowEvent::ScaleFactorChanged { .. } => {
                let engine = WebEngine {
                    shared: shared.clone(),
                };
                engine.relayout(window);
                // Moved with its size unchanged, by the user: a drag.
                let size = frame.inner_size().ok();
                let same = std::mem::replace(&mut *lock(&last_size), size) == size;
                if matches!(e, tauri::WindowEvent::Moved(_)) && same && engine.window_moving() {
                    shared.emit(EngineEvent::WindowDragged { window });
                }
            }
            tauri::WindowEvent::Focused(true) => {
                let engine = WebEngine {
                    shared: shared.clone(),
                };
                if engine.focus_content(window, false) {
                    // Windows hands focus back to the frame while it
                    // activates, so the first key (F5, Ctrl+R…) went
                    // nowhere: settle it on the page once more.
                    let shared = shared.clone();
                    post_ui_delayed(150, move || {
                        WebEngine { shared }.focus_content(window, true);
                    });
                }
            }
            // Alt+F4, the taskbar, the close button: a window with a call in
            // it asks first (the browser answers `window_close`).
            tauri::WindowEvent::CloseRequested { api, .. } => {
                let calling = shared
                    .state()
                    .tabs
                    .values()
                    .any(|t| t.window == window && t.calling());
                if calling {
                    api.prevent_close();
                    shared.emit(EngineEvent::Accelerator {
                        window,
                        command: "window_close".to_owned(),
                    });
                }
            }
            tauri::WindowEvent::Destroyed => {
                let shared = shared.clone();
                post_ui(move || {
                    let mut engine = WebEngine { shared };
                    if engine.shared.state().windows.contains_key(&window) {
                        let _ = engine.close_window(window);
                    }
                    if engine.shared.config.quit_when_last_window_closes
                        && engine.shared.state().windows.is_empty()
                    {
                        quit();
                    }
                });
            }
            _ => {}
        });
        self.relayout(window);
        Ok(())
    }

    /// Focus the command bar if open, else the active page, else the sidebar.
    /// Put keyboard focus on what the window shows. `again`: the follow-up
    /// after activation. Returns whether focus was placed.
    fn focus_content(&self, window: WindowId, again: bool) -> bool {
        static LAST: Mutex<Option<std::time::Instant>> = Mutex::new(None);
        if again {
            // Only while the window is in front and its frame, not one of
            // its views, still holds the keyboard.
            let Some(native) = self.native(window) else {
                return false;
            };
            if !native.is_focused().unwrap_or(false) {
                return false;
            }
            #[cfg(windows)]
            if !native.hwnd().is_ok_and(win::frame_has_focus) {
                return false;
            }
        } else {
            // Focusing a view inside the window reports window focus again.
            let mut last = lock(&LAST);
            if last.is_some_and(|t| t.elapsed().as_millis() < 400) {
                return false;
            }
            *last = Some(std::time::Instant::now());
        }
        let (label, float) = {
            let st = self.shared.state();
            let Some(w) = st.windows.get(&window) else {
                return false;
            };
            (w.label.clone(), w.float_visible)
        };
        if float && let Some(v) = self.view(&format!("{label}-float")) {
            let _ = v.set_focus();
            return true;
        }
        if let Some(t) = self.panes(window).first()
            && let Some(v) = self.tab_view(*t)
        {
            let _ = v.set_focus();
            return true;
        }
        if let Some(v) = self.view(&format!("{label}-ui")) {
            let _ = v.set_focus();
            return true;
        }
        false
    }

    /// Create the web view of `tab` at `history[index]`.
    fn spawn_view(&self, tab: TabId, url: &str) -> Result<()> {
        let (window, profile, ui, generation, data_dir, ephemeral) = {
            let mut st = self.shared.state();
            let t = st.tabs.get_mut(&tab).ok_or(EngineError::UnknownTab(tab))?;
            t.generation += 1;
            t.live = true;
            t.pending = Pending::Load;
            t.doc_script = None;
            t.doc_source.clear();
            let (w, p, ui, g) = (t.window, t.profile, t.ui, t.generation);
            let prof = st.profiles.get(&p);
            let dir = prof.and_then(|p| p.data_dir.clone());
            (w, p, ui, g, dir, prof.is_some_and(|p| p.data_dir.is_none()))
        };
        let parsed = Url::parse(url).map_err(|_| EngineError::InvalidUrl(url.to_owned()))?;
        let popup = self.shared.state().popups.remove(&tab);
        // A page view made ahead of time for this window and profile:
        // making one takes WebView2 a good part of a second's frame budget
        // (~150 ms), so a new tab takes the spare and a new spare is made
        // when the browser is idle. dsurf's own pages (the Start page of a
        // new tab) get spares of their own.
        let spares = !ephemeral && !cfg!(test);
        let spare = (spares && popup.is_none())
            .then(|| self.take_spare(window, profile, ui))
            .flatten();
        let view = if let Some((view, bind)) = spare {
            *bind.lock().unwrap_or_else(|e| e.into_inner()) = Some((tab, generation));
            view
        } else {
            let label = format!("t{}-{generation}", tab.0);
            let bind: ViewBind = Arc::new(Mutex::new(Some((tab, generation))));
            let view = self.make_page_view(
                window,
                &label,
                ui,
                data_dir.as_ref(),
                ephemeral,
                &bind,
                popup,
            )?;
            let _ = view.hide();
            view
        };
        let ahead = {
            let mut st = self.shared.state();
            if let Some(t) = st.tabs.get_mut(&tab) {
                t.view_label = Some(view.label().to_owned());
            }
            st.ahead_views.remove(view.label())
        };
        if ahead.is_some() {
            wake_prepared(&view);
        }
        #[cfg(windows)]
        {
            if ui {
                win::note_ui_tab(view.label());
            }
            win::attach_tab(&view, self.shared.clone(), window, tab, generation, ui);
            if let Some(id) = popup {
                // The opener's window.open gets this view; WebView2 loads
                // the popup's page into it. Too late: load it as a page.
                win::hand_popup(&view, id, parsed.to_string());
                if spares {
                    self.spare_soon(window, profile, ui);
                }
                return Ok(());
            }
        }
        match ahead {
            // The page is there already: say what its load would have said.
            Some((there, loaded)) if there == url => {
                trace(&format!("[spare] page ready ahead, loaded {loaded}"));
                self.shared.on_commit(tab, generation, url);
                if loaded {
                    self.shared.emit(EngineEvent::LoadingChanged {
                        tab,
                        loading: false,
                    });
                }
            }
            // Another dsurf page: it takes the prepared page's place in the
            // view's history, and the prepared page must not be seen.
            Some((_, true)) => {
                let to = serde_json::Value::from(url);
                let _ = view.eval(format!(
                    "document.documentElement.style.visibility = 'hidden'; location.replace({to})"
                ));
            }
            _ => {
                let _ = view.navigate(parsed);
            }
        }
        if spares {
            self.spare_soon(window, profile, ui);
        }
        Ok(())
    }

    /// Keep `url` (a dsurf page) loaded and drawn in `window`'s spare view,
    /// so a tab opened on exactly that address shows it at once.
    /// `None`: nothing is prepared from now on.
    pub fn prepare_page(&self, window: WindowId, url: Option<&str>) {
        let mut st = self.shared.state();
        match url {
            Some(u) => st.ahead.insert(window, u.to_owned()),
            None => st.ahead.remove(&window),
        };
    }

    /// Run `script` in the page prepared for `window` ([`Self::prepare_page`]).
    pub fn prepared_execute(&self, window: WindowId, script: &str) {
        let labels: Vec<String> = {
            let st = self.shared.state();
            st.spares
                .iter()
                .filter(|((w, _, ui), (l, _))| {
                    *w == window && *ui && st.ahead_views.contains_key(l)
                })
                .map(|(_, (l, _))| l.clone())
                .collect()
        };
        for v in labels.iter().filter_map(|l| self.view(l)) {
            wake_prepared(&v);
            let _ = v.eval(script);
            rest_prepared(self.shared.clone(), v.label().to_owned(), 0);
        }
    }

    /// Take the spare page view of `window` for `profile`, if one is ready.
    fn take_spare(
        &self,
        window: WindowId,
        profile: ProfileId,
        ui: bool,
    ) -> Option<(tauri::Webview, ViewBind)> {
        let (label, bind) = self.shared.state().spares.remove(&(window, profile, ui))?;
        Some((self.view(&label)?, bind))
    }

    /// Make a spare page view for `window` and `profile` shortly (when the
    /// UI thread is likely idle), unless there is one.
    fn spare_soon(&self, window: WindowId, profile: ProfileId, ui: bool) {
        spare_when_idle(self.shared.clone(), window, profile, ui, SPARE_DELAY_MS, 0);
    }
}

/// Every 20 s while dsurf is in front, read how much memory each page tab
/// uses (shown in its sidebar tooltip). Never while in the background.
#[cfg(windows)]
fn memory_loop(shared: std::sync::Weak<Shared>, after: u64) {
    post_ui_delayed(after, move || {
        let Some(s) = shared.upgrade() else { return };
        // Tests may read it while in the background.
        let any = std::env::var_os("DSURF_MEM_ANY").is_some();
        if any || win::dsurf_in_front() {
            let labels: Vec<(TabId, String)> = s
                .state()
                .tabs
                .iter()
                .filter(|(_, t)| t.live && !t.ui)
                .map(|(id, t)| (*id, t.label(*id)))
                .collect();
            let views = labels
                .into_iter()
                .filter_map(|(id, l)| Some((id, s.app.get_webview(&l)?)))
                .collect();
            win::tab_memory(views, s.clone());
        }
        memory_loop(shared, 20_000);
    });
}

/// Show a glass popup (command bar, menu). Shown once, then only cloaked
/// and uncloaked: showing a glass window costs Windows ~20 ms.
fn popup_show(h: &tauri::Window) {
    #[cfg(windows)]
    if h.is_visible().unwrap_or(false)
        && let Ok(hwnd) = h.hwnd()
    {
        win::set_cloak(hwnd, false);
        return;
    }
    let _ = h.show();
}

/// Put a glass popup away: cloaked and moved off screen (no click can land
/// on it), the keyboard back to its dsurf window. Hiding costs ~20-30 ms.
fn popup_hide(h: &tauri::Window, owner: &tauri::Window) {
    #[cfg(windows)]
    if h.is_visible().unwrap_or(false)
        && let Ok(hwnd) = h.hwnd()
    {
        let had_focus = win::is_foreground(hwnd);
        win::set_cloak(hwnd, true);
        let _ = h.set_position(tauri::PhysicalPosition::new(-32000, -32000));
        if had_focus {
            let _ = owner.set_focus();
        }
        return;
    }
    let _ = owner;
    let _ = h.hide();
}

/// Motion on dsurf's own screens: `None` follows Windows' animation
/// setting, `Some(true)` always animates, `Some(false)` never does.
static MOTION: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn motion() -> Option<bool> {
    match MOTION.load(Ordering::Relaxed) {
        1 => Some(true),
        2 => Some(false),
        _ => None,
    }
}

/// When the engine was made (launch).
fn started_at() -> std::time::Instant {
    static AT: OnceLock<std::time::Instant> = OnceLock::new();
    *AT.get_or_init(std::time::Instant::now)
}

/// Run `f` once the user is not busy in dsurf (see [`spare_when_idle`]).
fn when_idle(
    shared: Arc<Shared>,
    after: u64,
    tries: u32,
    f: impl FnOnce(&WebEngine) + Send + 'static,
) {
    post_ui_delayed(after, move || {
        #[cfg(windows)]
        if win::idle_ms() < SPARE_IDLE_MS && win::dsurf_in_front() {
            let next = if tries < 80 { 750 } else { 5000 };
            when_idle(shared, next, tries.saturating_add(1), f);
            return;
        }
        #[cfg(not(windows))]
        let _ = tries;
        f(&WebEngine { shared });
    });
}

/// Make the spare once the user has not touched mouse or keyboard for a
/// moment, or is in another app (making a view holds the UI thread
/// ~100–200 ms).
fn spare_when_idle(
    shared: Arc<Shared>,
    window: WindowId,
    profile: ProfileId,
    ui: bool,
    after: u64,
    tries: u32,
) {
    #[cfg(not(windows))]
    let _ = tries;
    post_ui_delayed(after, move || {
        // Not while the user is busy in dsurf; any time they are in another
        // app. Busy for long: look again now and then.
        #[cfg(windows)]
        if win::idle_ms() < SPARE_IDLE_MS && win::dsurf_in_front() {
            let next = if tries < 80 { 750 } else { 5000 };
            spare_when_idle(shared, window, profile, ui, next, tries.saturating_add(1));
            return;
        }
        let engine = WebEngine { shared };
        let data_dir = {
            let st = engine.shared.state();
            if st.spares.contains_key(&(window, profile, ui)) || !st.windows.contains_key(&window) {
                return;
            }
            match st.profiles.get(&profile) {
                Some(p) if p.data_dir.is_some() => p.data_dir.clone(),
                _ => return,
            }
        };
        let n = engine.next_id();
        let label = format!("spare{n}");
        let bind: ViewBind = Arc::new(Mutex::new(None));
        if let Ok(view) = timed("eng:make_spare", || {
            engine.make_page_view(window, &label, ui, data_dir.as_ref(), false, &bind, None)
        }) {
            let _ = view.hide();
            let ahead = {
                let mut st = engine.shared.state();
                st.spares
                    .insert((window, profile, ui), (label.clone(), bind));
                let url = st.ahead.get(&window).filter(|_| ui).cloned();
                if let Some(u) = &url {
                    st.ahead_views.insert(label.clone(), (u.clone(), false));
                }
                url
            };
            if let Some(url) = ahead.and_then(|u| Url::parse(&u).ok()) {
                // Laid out at its real size, so nothing moves when it shows.
                engine.card_rect(window).place(&view);
                #[cfg(windows)]
                win::prepare_ui_view(&view);
                let _ = view.navigate(url);
                rest_prepared(engine.shared.clone(), label.clone(), 0);
            }
            release_spare_when_quiet(engine.shared, (window, profile, ui), label);
        }
    });
}

/// A prepared page rests until a new tab takes it: paused like a sleeping
/// tab, so it costs little memory and no work at all. It wakes in a few ms.
const PREPARED_REST_MS: u64 = 3000;

/// Let the prepared page `label` rest once it has loaded and been drawn.
fn rest_prepared(shared: Arc<Shared>, label: String, tries: u32) {
    post_ui_delayed(PREPARED_REST_MS, move || {
        let loaded = match shared.state().ahead_views.get(&label) {
            Some((_, loaded)) => *loaded,
            None => return, // a tab took it
        };
        if loaded {
            #[cfg(windows)]
            if let Some(v) = (WebEngine { shared }).view(&label) {
                win::set_memory_low(&v, true);
                win::suspend(&v);
            }
        } else if tries < 20 {
            rest_prepared(shared, label, tries + 1);
        }
    });
}

fn wake_prepared(view: &tauri::Webview) {
    #[cfg(windows)]
    {
        win::resume(view);
        win::set_memory_low(view, false);
    }
    #[cfg(not(windows))]
    let _ = view;
}

/// Close the spare `label` once browsing has been quiet for
/// [`SPARE_QUIET_MS`], unless a tab took it first.
fn release_spare_when_quiet(shared: Arc<Shared>, key: (WindowId, ProfileId, bool), label: String) {
    post_ui_delayed(SPARE_QUIET_MS, move || {
        let quiet = {
            let mut st = shared.state();
            if st.spares.get(&key).is_none_or(|(l, _)| *l != label) {
                return; // taken or replaced
            }
            // A prepared page stays: it is what makes a new tab instant, and
            // a new tab after a long read is the usual case.
            if st.ahead_views.contains_key(&label) {
                return;
            }
            let quiet = st
                .last_browse
                .is_none_or(|t| t.elapsed().as_millis() >= u128::from(SPARE_QUIET_MS));
            if quiet {
                st.spares.remove(&key);
            }
            quiet
        };
        if !quiet {
            release_spare_when_quiet(shared, key, label);
            return;
        }
        let engine = WebEngine { shared };
        if let Some(v) = engine.view(&label) {
            trace(&format!("[spare] let go {label}"));
            let _ = v.close();
        }
    });
}

impl WebEngine {
    /// At start: bring up the page processes of `profile` while the window is
    /// being made. Nothing waits for it; without it the first page view
    /// starts them itself.
    pub fn warm_pages(&self, profile: ProfileId) {
        #[cfg(windows)]
        if let Some(dir) = self
            .shared
            .state()
            .profiles
            .get(&profile)
            .and_then(|p| p.data_dir.clone())
        {
            win::warm_pages(&dir, page_browser_args());
        }
        #[cfg(not(windows))]
        let _ = profile;
    }

    /// A new (blank, hidden-to-be) page view in `window`. Its events go to
    /// the tab `bind` names (none yet for a spare).
    #[allow(clippy::too_many_arguments)]
    fn make_page_view(
        &self,
        window: WindowId,
        label: &str,
        ui: bool,
        data_dir: Option<&PathBuf>,
        ephemeral: bool,
        bind: &ViewBind,
        popup: Option<u64>,
    ) -> Result<tauri::Webview> {
        if self.native(window).is_none() {
            return Err(EngineError::UnknownWindow(window));
        }
        insist("page view", &self.shared.config.root_cache_path, || {
            self.try_page_view(window, label, ui, data_dir, ephemeral, bind, popup)
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn try_page_view(
        &self,
        window: WindowId,
        label: &str,
        ui: bool,
        data_dir: Option<&PathBuf>,
        ephemeral: bool,
        bind: &ViewBind,
        popup: Option<u64>,
    ) -> Result<tauri::Webview> {
        let native = self
            .native(window)
            .ok_or(EngineError::UnknownWindow(window))?;
        let data_dir = data_dir.cloned();
        // Start blank: the real page loads once the WebView2 hooks are on,
        // or its first requests and commit would be missed.
        let blank = Url::parse("about:blank").expect("about:blank parses");
        let mut b = WebviewBuilder::new(label, WebviewUrl::External(blank))
            .use_https_scheme(true)
            .devtools(true)
            .zoom_hotkeys_enabled(false)
            // The window's colour until the page is there (then white, see
            // `attach_tab`): no white card while a site is still loading.
            .background_color(argb_color(if cfg!(windows) {
                self.shared
                    .state()
                    .windows
                    .get(&window)
                    .map_or_else(start_background, |w| w.background)
            } else {
                0xFF_FF_FF_FF
            }));
        if ui {
            // dsurf's own pages paint their background (glass: partly
            // see-through over the window's glass).
            b = b.transparent(true).background_color(Color(0, 0, 0, 0));
        } else {
            // Files dragged in from Explorer go to the page itself (uploads,
            // or the file opens in the tab), as in other browsers.
            b = b.disable_drag_drop_handler();
            // Chrome extensions (WebView2). Every page view shares the
            // setting: views with different settings may not share a data
            // folder, and dsurf's own views keep theirs in "UI".
            b = b
                .browser_extensions_enabled(true)
                .additional_browser_args(page_browser_args());
        }
        if let Some(dir) = data_dir.filter(|_| !ui) {
            b = b.data_directory(dir);
        } else if ephemeral && !ui {
            b = b.incognito(true);
        } else if ui {
            b = b.data_directory(self.shared.config.root_cache_path.join("UI"));
        }
        // A popup's view shares its opener's WebView2 environment.
        #[cfg(windows)]
        if let Some(env) = popup.and_then(win::popup_env) {
            b = b.with_environment(env);
        }
        #[cfg(not(windows))]
        let _ = popup;
        let (s, bound) = (self.shared.clone(), bind.clone());
        b = b.on_document_title_changed(move |_, title| {
            if let Some((tab, generation)) = bound_to(&bound)
                && s.is_current(tab, generation)
            {
                s.on_title(tab, generation, title);
            }
        });
        let (s, bound) = (self.shared.clone(), bind.clone());
        b = b.on_page_load(move |view, p| {
            let Some((tab, generation)) = bound_to(&bound) else {
                // A page made ahead of time is ready.
                if matches!(p.event(), PageLoadEvent::Finished)
                    && let Some(a) = s.state().ahead_views.get_mut(view.label())
                    && p.url().as_str() == a.0
                {
                    a.1 = true;
                }
                return;
            };
            if !s.is_current(tab, generation) {
                return;
            }
            let loading = matches!(p.event(), PageLoadEvent::Started);
            // WebView2 reports commits through SourceChanged, which stays
            // quiet for a blank page loaded over the starting blank page.
            if loading && (cfg!(not(windows)) || p.url().as_str() == "about:blank") {
                s.on_commit(tab, generation, p.url().as_str());
            }
            s.emit(EngineEvent::LoadingChanged { tab, loading });
            if !loading {
                // Cosmetic filtering once the document exists.
                let url = p.url().to_string();
                if let Some(css) = s
                    .config
                    .request_filter
                    .as_ref()
                    .and_then(|f| f.cosmetic_css(&url))
                {
                    let s2 = s.clone();
                    post_ui(move || {
                        if let Some(v) = (WebEngine { shared: s2 }).tab_view(tab) {
                            let _ = v.eval(cosmetic_injector(&css));
                        }
                    });
                }
            }
        });
        let (s, bound) = (self.shared.clone(), bind.clone());
        b = b.on_download(move |_, event| match bound_to(&bound) {
            Some((tab, _)) => on_download(&s, tab, event),
            None => false,
        });
        #[cfg(not(windows))]
        {
            let (s, bound) = (self.shared.clone(), bind.clone());
            b = b.on_new_window(move |url, _| {
                if let Some((tab, generation)) = bound_to(&bound)
                    && s.is_current(tab, generation)
                {
                    s.emit(EngineEvent::PopupRequested {
                        tab,
                        url: url.to_string(),
                        background: false,
                        glance: false,
                    });
                }
                tauri::webview::NewWindowResponse::Deny
            });
        }
        native
            .add_child_fresh(
                b,
                LogicalPosition::new(0.0, 0.0),
                LogicalSize::new(1.0, 1.0),
            )
            .map_err(|e| EngineError::Backend(format!("tab view: {e}")))
    }

    fn drop_view(&self, tab: TabId) {
        let label = {
            let mut st = self.shared.state();
            let Some(t) = st.tabs.get_mut(&tab) else {
                return;
            };
            if !t.live {
                return;
            }
            t.live = false;
            t.audible = false;
            t.in_call = None;
            t.label(tab)
        };
        if let Some(v) = self.view(&label) {
            let _ = v.close();
        }
    }

    // ------------------------------------------------------------ shell API

    pub fn set_window_background(&self, window: WindowId, argb: u32) {
        if let Some(w) = self.shared.state().windows.get_mut(&window) {
            w.background = argb;
        }
        if let Some(n) = self.native(window) {
            apply_window_fill(&n, argb, self.shared.glass.load(Ordering::Relaxed));
        }
    }

    /// Turn the Mica glass behind the sidebar and window frame on or off.
    /// Windows 11 only; elsewhere the window keeps its solid colour.
    pub fn set_glass(&self, on: bool) {
        let on = on && glass_supported();
        self.shared.glass.store(on, Ordering::Relaxed);
        let ids: Vec<(WindowId, u32)> = self
            .shared
            .state()
            .windows
            .iter()
            .map(|(id, w)| (*id, w.background))
            .collect();
        for (id, bg) in ids {
            if let Some(n) = self.native(id) {
                apply_window_fill(&n, bg, on);
            }
            let label = self
                .shared
                .state()
                .windows
                .get(&id)
                .map(|w| w.label.clone());
            if let Some(h) = label.and_then(|l| self.float_host(&l)) {
                self.float_host_glass(&h);
            }
        }
    }

    /// Put downloads in folders by file "type" or by "site" ("" = no).
    pub fn set_download_sort(&self, how: &str) {
        how.clone_into(&mut lock(&self.shared.download_sort));
    }

    /// How much of the processor each tab's page used since the last call
    /// (percent of the whole computer, as Task Manager shows it).
    pub fn tab_cpu(&self) -> HashMap<TabId, f64> {
        #[cfg(windows)]
        {
            let pids = lock(&self.shared.tab_pid).clone();
            let mut seen = lock(&self.shared.cpu_seen);
            let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
            let mut used: HashMap<u32, f64> = HashMap::new();
            let mut next = HashMap::new();
            for (pid, _) in pids.values() {
                if next.contains_key(pid) {
                    continue;
                }
                let Some(t) = win::cpu_time(*pid) else {
                    continue;
                };
                let now = std::time::Instant::now();
                if let Some((was, at)) = seen.get(pid) {
                    let wall = now.duration_since(*at).as_secs_f64() * 1e7 * cores;
                    if wall > 0.0 {
                        used.insert(*pid, t.saturating_sub(*was) as f64 / wall * 100.0);
                    }
                }
                next.insert(*pid, (t, now));
            }
            *seen = next;
            pids.iter()
                .filter_map(|(t, (pid, share))| Some((*t, used.get(pid)? / *share as f64)))
                .collect()
        }
        #[cfg(not(windows))]
        HashMap::new()
    }

    pub fn set_download_dir(&self, dir: PathBuf) {
        *lock(&self.shared.download_dir) = Some(dir);
    }

    /// Native window handle (Windows HWND as an integer).
    pub fn native_window_handle(&self, window: WindowId) -> Option<isize> {
        #[cfg(windows)]
        {
            self.native(window)?.hwnd().ok().map(|h| h.0 as isize)
        }
        #[cfg(not(windows))]
        {
            let _ = window;
            None
        }
    }

    /// Run JavaScript in the sidebar page.
    pub fn ui_execute(&self, window: WindowId, script: &str) {
        let label = self
            .shared
            .state()
            .windows
            .get(&window)
            .map(|w| format!("{}-ui", w.label));
        if let Some(v) = label.and_then(|l| self.view(&l)) {
            let _ = v.eval(script);
        }
    }

    pub fn float_show(&self, window: WindowId) {
        self.float_prepare_view(window);
        self.wake_ui(window, "-float");
        if let Some(w) = self.shared.state().windows.get_mut(&window) {
            w.float_visible = true;
            w.float_shown = Some(std::time::Instant::now());
        }
        timed("eng:float_relayout", || self.relayout(window));
        timed("eng:float_focus", || self.float_focus(window));
    }

    fn float_prepare_view(&self, window: WindowId) {
        let (label, created) = {
            let st = self.shared.state();
            let Some(w) = st.windows.get(&window) else {
                return;
            };
            (w.label.clone(), w.float_created)
        };
        if created || self.shared.config.ui.is_none() {
            return;
        }
        let Some(native) = self.native(window) else {
            return;
        };
        // Windows 11: the bar is its own small window over dsurf, so the
        // glass behind it blurs the page and desktop (a view inside the
        // window cannot see the page under it).
        if glass_supported() {
            let Ok(url) = Url::parse(&ui_url(window, "float.html?pop=1")) else {
                return;
            };
            let b = ui_builder(&format!("{label}-float"), url, &self.shared, window, true);
            let host = WindowBuilder::new(self.app(), format!("{label}-floatwin"))
                .title("dsurf")
                .decorations(false)
                .transparent(true)
                .skip_taskbar(true)
                .resizable(false)
                .shadow(true)
                .visible(false)
                .inner_size(600.0, 120.0)
                .parent(&native)
                .and_then(WindowBuilder::build);
            let Ok(host) = host else {
                return;
            };
            self.float_host_glass(&host);
            #[cfg(windows)]
            if let Ok(hwnd) = host.hwnd() {
                win::hook_frame(hwnd, self.shared.clone(), window);
            }
            if host
                .add_child_fresh(
                    b,
                    LogicalPosition::new(0.0, 0.0),
                    LogicalSize::new(600.0, 120.0),
                )
                .is_ok()
                && let Some(w) = self.shared.state().windows.get_mut(&window)
            {
                w.float_created = true;
            }
            return;
        }
        let Ok(url) = Url::parse(&ui_url(window, "float.html")) else {
            return;
        };
        let b = ui_builder(&format!("{label}-float"), url, &self.shared, window, true);
        if let Ok(v) = native.add_child_fresh(
            b,
            LogicalPosition::new(0.0, 0.0),
            LogicalSize::new(1.0, 1.0),
        ) {
            let _ = v.hide();
            if let Some(w) = self.shared.state().windows.get_mut(&window) {
                w.float_created = true;
            }
        }
    }

    /// dsurf's own hidden views (command bar, side panels, menu) give back
    /// memory they do not need once unused for a while; they stay loaded
    /// and open as fast. Web pages are never touched here.
    fn rest_ui_later(&self, window: WindowId) {
        when_idle(self.shared.clone(), UI_REST_MS, 0, move |engine| {
            let Some((label, float, dock)) = engine
                .shared
                .state()
                .windows
                .get(&window)
                .map(|w| (w.label.clone(), w.float_visible, w.dock_visible))
            else {
                return;
            };
            for (end, shown) in [
                ("-float", float),
                ("-dock", dock),
                ("-dock-hub", dock),
                ("-menu", false),
            ] {
                let l = format!("{label}{end}");
                if !shown
                    && let Some(v) = engine.view(&l)
                    && RESTING.with(|r| r.borrow_mut().insert(l))
                {
                    #[cfg(windows)]
                    win::set_memory_low(&v, true);
                    #[cfg(not(windows))]
                    let _ = v;
                }
            }
        });
    }

    /// The view is about to show: back to normal memory use.
    fn wake_ui(&self, window: WindowId, end: &str) {
        let Some(label) = self
            .shared
            .state()
            .windows
            .get(&window)
            .map(|w| format!("{}{end}", w.label))
        else {
            return;
        };
        if RESTING.with(|r| r.borrow_mut().remove(&label))
            && let Some(v) = self.view(&label)
        {
            #[cfg(windows)]
            win::set_memory_low(&v, false);
            #[cfg(not(windows))]
            let _ = v;
        }
    }

    /// The command bar's own window (Windows 11), if it has one.
    fn float_host(&self, label: &str) -> Option<tauri::Window> {
        self.app().get_window(&format!("{label}-floatwin"))
    }

    /// Glass (or clear) behind the command bar's window, rounded corners.
    fn float_host_glass(&self, host: &tauri::Window) {
        let _ = host.set_background_color(Some(Color(0, 0, 0, 0)));
        #[cfg(windows)]
        if let Ok(hwnd) = host.hwnd() {
            win::round_corners(hwnd);
            win::set_glass(
                hwnd,
                self.shared.glass.load(Ordering::Relaxed) && win::supports_acrylic(),
                true,
            );
        }
    }

    /// Create the command bar ahead of time, hidden (it opens instantly).
    /// Make the command bar ahead of time, once the user is idle (making
    /// it holds the UI thread ~150 ms; Ctrl+L before then makes it at once).
    pub fn float_prepare(&self, window: WindowId) {
        when_idle(self.shared.clone(), 1500, 0, move |engine| {
            engine.float_prepare_view(window);
            engine.rest_ui_later(window);
        });
    }

    /// The right-click menu's page loaded: show a menu asked for meanwhile.
    pub fn menu_ready(&self, window: WindowId) {
        lock(&self.shared.menu_loaded).insert(window);
        let pending = lock(&self.shared.menu_pending).remove(&window);
        if let Some((at, w, h, script)) = pending {
            self.menu_show(window, at, w, h, &script);
        }
    }

    /// The glass right-click menu's window (Windows 11), made on the first
    /// right-click in `window` and kept, hidden, for the next ones.
    fn menu_prepare(&self, window: WindowId) {
        if !glass_supported() || self.shared.config.ui.is_none() {
            return;
        }
        let Some(native) = self.native(window) else {
            return;
        };
        let Some(label) = self
            .shared
            .state()
            .windows
            .get(&window)
            .map(|w| w.label.clone())
        else {
            return;
        };
        if self.app().get_window(&format!("{label}-menuwin")).is_some() {
            return;
        }
        let Ok(url) = Url::parse(&ui_url(window, "menu.html")) else {
            return;
        };
        let host = WindowBuilder::new(self.app(), format!("{label}-menuwin"))
            .title("dsurf")
            .decorations(false)
            .transparent(true)
            .skip_taskbar(true)
            .resizable(false)
            .shadow(true)
            .visible(false)
            .inner_size(240.0, 200.0)
            .parent(&native)
            .and_then(WindowBuilder::build);
        let Ok(host) = host else {
            return;
        };
        self.float_host_glass(&host);
        let b = ui_builder(&format!("{label}-menu"), url, &self.shared, window, true);
        let _ = host.add_child_fresh(
            b,
            LogicalPosition::new(0.0, 0.0),
            LogicalSize::new(240.0, 200.0),
        );
    }

    /// Show the glass right-click menu at the mouse pointer: `w`×`h` DIP,
    /// filled by `script` (run in menu.html).
    /// `at`: the page view and the point in it (pixels) it was asked for;
    /// `None` = the mouse pointer.
    pub fn menu_show(
        &self,
        window: WindowId,
        at: Option<(TabId, i32, i32)>,
        w: f64,
        h: f64,
        script: &str,
    ) -> bool {
        self.menu_prepare(window);
        self.wake_ui(window, "-menu");
        if !lock(&self.shared.menu_loaded).contains(&window) {
            // First menu in this window: shown once its page has loaded.
            lock(&self.shared.menu_pending).insert(window, (at, w, h, script.to_owned()));
            return true;
        }
        let Some(label) = self
            .shared
            .state()
            .windows
            .get(&window)
            .map(|x| x.label.clone())
        else {
            return false;
        };
        let (Some(host), Some(view), Some(native)) = (
            self.app().get_window(&format!("{label}-menuwin")),
            self.view(&format!("{label}-menu")),
            self.native(window),
        ) else {
            return false;
        };
        let scale = native.scale_factor().unwrap_or(1.0);
        #[cfg(windows)]
        let (mut x, mut y) = win::cursor_pos();
        #[cfg(not(windows))]
        let (mut x, mut y) = (0, 0);
        if let Some((tab, px, py)) = at
            && let Some(v) = self.tab_view(tab)
            && let (Ok(vp), Ok(wp)) = (v.position(), native.inner_position())
        {
            x = wp.x + vp.x + px;
            y = wp.y + vp.y + py;
        }
        // Keep it on the screen the pointer is on.
        let (pw, ph) = ((w * scale).round() as i32, (h * scale).round() as i32);
        if let Ok(Some(m)) = native.current_monitor() {
            let (mx, my) = (m.position().x, m.position().y);
            let (mw, mh) = (m.size().width as i32, m.size().height as i32);
            if x + pw > mx + mw {
                x = (x - pw).max(mx);
            }
            if y + ph > my + mh {
                y = (y - ph).max(my);
            }
        }
        // Full size first, then the items (a view that grows after drawing
        // can leave its new strip unpainted).
        let _ = host.set_position(tauri::PhysicalPosition::new(x, y));
        let _ = host.set_size(LogicalSize::new(w, h));
        let _ = view.set_position(LogicalPosition::new(0.0, 0.0));
        let _ = view.set_size(LogicalSize::new(w, h));
        let _ = view.eval(script);
        popup_show(&host);
        let _ = host.set_focus();
        let _ = view.set_focus();
        #[cfg(windows)]
        if let Ok(hwnd) = native.hwnd() {
            win::keep_active_look(hwnd);
        }
        true
    }

    /// Resize the open menu (a submenu was opened).
    pub fn menu_resize(&self, window: WindowId, w: f64, h: f64) {
        let Some(label) = self
            .shared
            .state()
            .windows
            .get(&window)
            .map(|x| x.label.clone())
        else {
            return;
        };
        if let (Some(host), Some(view)) = (
            self.app().get_window(&format!("{label}-menuwin")),
            self.view(&format!("{label}-menu")),
        ) {
            let _ = host.set_size(LogicalSize::new(w, h));
            let _ = view.set_size(LogicalSize::new(w, h));
        }
    }

    /// Run JavaScript in the right-click menu's page.
    pub fn menu_execute(&self, window: WindowId, script: &str) {
        let label = self
            .shared
            .state()
            .windows
            .get(&window)
            .map(|x| format!("{}-menu", x.label));
        if let Some(v) = label.and_then(|l| self.view(&l)) {
            let _ = v.eval(script);
        }
    }

    pub fn menu_hide(&self, window: WindowId) {
        let Some(label) = self
            .shared
            .state()
            .windows
            .get(&window)
            .map(|x| x.label.clone())
        else {
            return;
        };
        if let (Some(host), Some(native)) = (
            self.app().get_window(&format!("{label}-menuwin")),
            self.native(window),
        ) {
            popup_hide(&host, &native);
        }
        self.rest_ui_later(window);
    }

    /// Answer a `ContextMenu` event: the picked command, or `None`.
    pub fn context_menu_answer(&self, id: u64, cmd: Option<i32>) {
        #[cfg(windows)]
        win::answer_menu(id, cmd);
        #[cfg(not(windows))]
        let _ = (id, cmd);
    }

    pub fn float_resize(&self, window: WindowId, height: i32) {
        if let Some(w) = self.shared.state().windows.get_mut(&window) {
            w.float_height = height.clamp(60, 600);
        }
        if self.float_visible(window) {
            self.relayout(window);
        }
    }

    pub fn float_focus(&self, window: WindowId) {
        let label = self
            .shared
            .state()
            .windows
            .get(&window)
            .map(|w| w.label.clone());
        let Some(label) = label else { return };
        if let Some(h) = self.float_host(&label) {
            timed("eng:ff_window", || {
                let _ = h.set_focus();
            });
        }
        if let Some(v) = self.view(&format!("{label}-float")) {
            timed("eng:ff_view", || {
                let _ = v.set_focus();
            });
        }
        // The bar's window is active now; dsurf's window keeps its active
        // look so the glass behind the sidebar does not turn solid.
        #[cfg(windows)]
        if self.float_host(&label).is_some()
            && let Some(n) = self.native(window)
            && let Ok(hwnd) = n.hwnd()
        {
            timed("eng:ff_active_look", || win::keep_active_look(hwnd));
        }
    }

    pub fn float_hide(&self, window: WindowId) {
        if let Some(w) = self.shared.state().windows.get_mut(&window) {
            w.float_visible = false;
        }
        self.relayout(window);
        self.rest_ui_later(window);
    }

    /// Whether the window is the foreground window.
    pub fn window_focused(&self, window: WindowId) -> bool {
        self.native(window)
            .is_some_and(|n| n.is_focused().unwrap_or(true))
    }

    /// Whether the float bar was shown in the last 600 ms (focus is still
    /// moving to it).
    pub fn float_settling(&self, window: WindowId) -> bool {
        self.shared
            .state()
            .windows
            .get(&window)
            .and_then(|w| w.float_shown)
            .is_some_and(|t| t.elapsed().as_millis() < 600)
    }

    pub fn float_visible(&self, window: WindowId) -> bool {
        self.shared
            .state()
            .windows
            .get(&window)
            .is_some_and(|w| w.float_visible)
    }

    pub fn float_execute(&self, window: WindowId, script: &str) {
        let label = self
            .shared
            .state()
            .windows
            .get(&window)
            .map(|w| format!("{}-float", w.label));
        if let Some(v) = label.and_then(|l| self.view(&l)) {
            let _ = v.eval(script);
        }
    }

    /// Show `page` in the right dock, `width` DIP wide (≤ 0: fill the
    /// content area, tabs hidden).
    pub fn dock_show(&self, window: WindowId, page: &str, width: i32) {
        let (label, old) = {
            let st = self.shared.state();
            let Some(w) = st.windows.get(&window) else {
                return;
            };
            (w.label.clone(), w.dock_main_page.clone())
        };
        let dock_label = dock_label(&label, page);
        let own_view = dock_label != format!("{label}-dock");
        self.wake_ui(window, "-dock");
        self.wake_ui(window, "-dock-hub");
        let url = ui_url(window, page);
        match self.view(&dock_label) {
            Some(v) => {
                if !own_view
                    && old.as_deref() != Some(page)
                    && let Ok(u) = Url::parse(&url)
                {
                    let _ = v.navigate(u);
                }
            }
            None => {
                let Some(native) = self.native(window) else {
                    return;
                };
                let Ok(u) = Url::parse(&url) else { return };
                let b = ui_builder(&dock_label, u, &self.shared, window, true);
                if native
                    .add_child_fresh(
                        b,
                        LogicalPosition::new(0.0, 0.0),
                        LogicalSize::new(1.0, 1.0),
                    )
                    .is_err()
                {
                    return;
                }
            }
        }
        if let Some(w) = self.shared.state().windows.get_mut(&window) {
            w.dock = Some((page.to_owned(), width));
            w.dock_visible = true;
            if !own_view {
                w.dock_main_page = Some(page.to_owned());
            }
        }
        self.relayout(window);
    }

    /// Load `page` into the window's (hidden) dock once the user is idle,
    /// so the first time the panel opens it only has to show.
    pub fn dock_prepare_soon(&self, window: WindowId, page: &str) {
        // Soon after start (the command bar's window is made at 1.5 s),
        // still only while the user is not busy in dsurf.
        when_idle(self.shared.clone(), 2000, 0, {
            let page = page.to_owned();
            move |engine| engine.dock_prepare(window, &page)
        });
    }

    /// Load `page` into the hidden dock right away (the pointer is on its
    /// button: the click that follows only has to show it).
    pub fn dock_prepare_now(&self, window: WindowId, page: &str) {
        self.dock_prepare(window, page);
    }

    fn dock_prepare(&self, window: WindowId, page: &str) {
        let label = {
            let st = self.shared.state();
            let Some(w) = st.windows.get(&window) else {
                return;
            };
            let own_view = dock_label(&w.label, page) != format!("{}-dock", w.label);
            if (w.dock.is_some() && !own_view) || w.hidden {
                return;
            }
            w.label.clone()
        };
        let dock_label = dock_label(&label, page);
        let own_view = dock_label != format!("{label}-dock");
        if self.view(&dock_label).is_some() {
            return;
        }
        let (Some(native), Ok(u)) = (self.native(window), Url::parse(&ui_url(window, page))) else {
            return;
        };
        let b = ui_builder(&dock_label, u, &self.shared, window, true);
        let Ok(view) = timed("eng:dock_prepare", || {
            native.add_child_fresh(
                b,
                LogicalPosition::new(0.0, 0.0),
                LogicalSize::new(1.0, 1.0),
            )
        }) else {
            return;
        };
        let _ = view.hide();
        // A page with its own view only gets made; the shared view is
        // the dock (hidden) until something else is shown.
        if !own_view && let Some(w) = self.shared.state().windows.get_mut(&window) {
            w.dock = Some((page.to_owned(), 0));
            w.dock_visible = false;
            w.dock_main_page = Some(page.to_owned());
        }
    }

    /// The next window opens hidden (the agent's window).
    pub fn open_next_window_hidden(&self) {
        self.shared.hide_next_window.store(true, Ordering::SeqCst);
    }

    pub fn window_show(&self, window: WindowId) {
        if let Some(w) = self.shared.state().windows.get_mut(&window) {
            w.hidden = false;
        }
        if let Some(n) = self.native(window) {
            let _ = n.show();
            let _ = n.set_focus();
        }
    }

    pub fn window_hidden(&self, window: WindowId) -> bool {
        self.shared
            .state()
            .windows
            .get(&window)
            .is_some_and(|w| w.hidden)
    }

    pub fn topbar_show(&self, window: WindowId, page: &str, height: i32) {
        let label = {
            let st = self.shared.state();
            let Some(w) = st.windows.get(&window) else {
                return;
            };
            format!("{}-top", w.label)
        };
        let url = ui_url(window, page);
        match self.view(&label) {
            Some(v) => {
                if !v.url().is_ok_and(|u| u.as_str().contains(page))
                    && let Ok(u) = Url::parse(&url)
                {
                    let _ = v.navigate(u);
                }
            }
            // Just after launch the strip's space is kept at once and its
            // view made when the user is idle, so the first page is not
            // held up (making a view holds the UI thread ~150 ms).
            None if started_at().elapsed() < std::time::Duration::from_secs(6) => {
                let page = page.to_owned();
                when_idle(self.shared.clone(), 300, 0, move |engine| {
                    engine.topbar_make(window, &page);
                });
            }
            None => {
                if !self.topbar_make_view(window, &label, &url) {
                    return;
                }
            }
        }
        if let Some(w) = self.shared.state().windows.get_mut(&window) {
            w.topbar = Some((page.to_owned(), height));
            w.topbar_visible = true;
        }
        self.relayout(window);
    }

    /// The strip's view, made later (see `topbar_show`), if still wanted.
    fn topbar_make(&self, window: WindowId, page: &str) {
        let label = {
            let st = self.shared.state();
            let Some(w) = st.windows.get(&window) else {
                return;
            };
            if w.topbar.as_ref().is_none_or(|(p, _)| p != page) {
                return;
            }
            format!("{}-top", w.label)
        };
        if self.view(&label).is_none()
            && self.topbar_make_view(window, &label, &ui_url(window, page))
        {
            self.relayout(window);
        }
    }

    fn topbar_make_view(&self, window: WindowId, label: &str, url: &str) -> bool {
        let Some(native) = self.native(window) else {
            return false;
        };
        let Ok(u) = Url::parse(url) else { return false };
        let b = ui_builder(label, u, &self.shared, window, true);
        native
            .add_child_fresh(
                b,
                LogicalPosition::new(0.0, 0.0),
                LogicalSize::new(1.0, 1.0),
            )
            .is_ok()
    }

    pub fn topbar_hide(&self, window: WindowId) {
        if let Some(w) = self.shared.state().windows.get_mut(&window) {
            w.topbar_visible = false;
        }
        self.relayout(window);
    }

    /// Pull the top strip down over the page, or let it slide back. The
    /// page keeps its place and size; only the strip's view moves. Can turn
    /// round half way.
    pub fn topbar_slide(&self, window: WindowId, open: bool) {
        let goal = f64::from(u8::from(open));
        let (from, glide) = {
            let mut st = self.shared.state();
            let Some(w) = st.windows.get_mut(&window) else {
                return;
            };
            if w.topbar_goal == goal {
                return;
            }
            w.topbar_goal = goal;
            w.topbar_glide += 1;
            (w.topbar_drop, w.topbar_glide)
        };
        self.topbar_step(window, from, goal, std::time::Instant::now(), glide);
    }

    fn topbar_step(
        &self,
        window: WindowId,
        from: f64,
        to: f64,
        start: std::time::Instant,
        glide: u64,
    ) {
        let t = (start.elapsed().as_secs_f64() * 1000.0 / TOPBAR_GLIDE_MS).min(1.0);
        // Starts softly, settles softly, and is quick in between.
        let eased = if t < 0.25 {
            4.0 * t * t
        } else {
            1.0 - (1.0 - t).powi(3) * 16.0 / 9.0
        };
        let drop = from + (to - from) * eased;
        let (label, top) = {
            let mut st = self.shared.state();
            let Some(w) = st.windows.get_mut(&window) else {
                return;
            };
            if w.topbar_glide != glide {
                return;
            }
            w.topbar_drop = drop;
            let Some((_, h)) = w.topbar.as_ref().filter(|_| w.topbar_visible) else {
                return;
            };
            (format!("{}-top", w.label), f64::from(*h))
        };
        if let Some(v) = self.view(&label) {
            topbar_rect(self.content_rect(window), top, drop).place(&v);
            if start.elapsed().as_millis() < 4 {
                raise(&v);
                // The command bar stays above it.
                if let Some(f) = self.view(&label.replace("-top", "-float"))
                    && self.float_visible(window)
                {
                    raise(&f);
                }
            }
        }
        if t < 1.0 {
            let shared = self.shared.clone();
            post_ui_delayed(8, move || {
                WebEngine { shared }.topbar_step(window, from, to, start, glide);
            });
        }
    }

    /// Whether the user is moving or sizing a dsurf window right now.
    pub fn window_moving(&self) -> bool {
        #[cfg(windows)]
        return win::in_move_loop();
        #[cfg(not(windows))]
        false
    }

    /// Whether the pointer is over the top `logical_h` pixels of `window`'s
    /// client area (the bookmarks strip). `None` when it cannot tell.
    pub fn cursor_in_top(&self, window: WindowId, logical_h: f64) -> Option<bool> {
        let native = self.native(window)?;
        let c = native.cursor_position().ok()?;
        let p = native.inner_position().ok()?;
        let s = native.inner_size().ok()?;
        let k = native.scale_factor().ok()?;
        let (x, y) = (c.x - f64::from(p.x), c.y - f64::from(p.y));
        Some(x >= 0.0 && x < f64::from(s.width) && y >= 0.0 && y < logical_h * k)
    }

    pub fn topbar_visible(&self, window: WindowId) -> bool {
        self.shared
            .state()
            .windows
            .get(&window)
            .is_some_and(|w| w.topbar_visible)
    }

    pub fn topbar_execute(&self, window: WindowId, script: &str) {
        let label = self
            .shared
            .state()
            .windows
            .get(&window)
            .map(|w| format!("{}-top", w.label));
        if let Some(v) = label.and_then(|l| self.view(&l)) {
            let _ = v.eval(script);
        }
    }

    pub fn dock_page(&self, window: WindowId) -> Option<String> {
        let st = self.shared.state();
        let w = st.windows.get(&window)?;
        w.dock_visible
            .then(|| w.dock.as_ref().map(|(p, _)| p.clone()))
            .flatten()
    }

    pub fn dock_hide(&self, window: WindowId) {
        if let Some(w) = self.shared.state().windows.get_mut(&window) {
            w.dock_visible = false;
        }
        self.relayout(window);
        self.rest_ui_later(window);
    }

    pub fn dock_visible(&self, window: WindowId) -> bool {
        self.shared
            .state()
            .windows
            .get(&window)
            .is_some_and(|w| w.dock_visible)
    }

    /// Runs `script` in the window's dock and in its dsurf page tabs
    /// (Settings, Library, Work and start pages read the same pushes).
    pub fn dock_execute(&self, window: WindowId, script: &str) {
        let labels: Vec<String> = {
            let st = self.shared.state();
            let dock = st.windows.get(&window).map(|w| dock_labels(&w.label));
            dock.into_iter()
                .flatten()
                .chain(
                    st.tabs
                        .iter()
                        .filter(|(_, t)| t.ui && t.live && t.window == window)
                        .map(|(id, t)| t.label(*id)),
                )
                .collect()
        };
        for v in labels.iter().filter_map(|l| self.view(l)) {
            let _ = v.eval(script);
        }
    }

    /// Run `script` in the dsurf page of `tab` (a UI tab).
    pub fn tab_ui_execute(&self, tab: TabId, script: &str) {
        let ui = self.shared.state().tabs.get(&tab).is_some_and(|t| t.ui);
        if ui && let Some(v) = self.tab_view(tab) {
            let _ = v.eval(script);
        }
    }

    /// The dsurf page a UI tab shows (e.g. `settings.html`).
    pub fn ui_tab_page(&self, tab: TabId) -> Option<String> {
        let st = self.shared.state();
        let t = st.tabs.get(&tab)?;
        if !t.ui {
            return None;
        }
        let url = &t.history.get(t.index)?.url;
        let rest = url.strip_prefix(ui_origin())?.trim_start_matches('/');
        Some(rest.split(['?', '#']).next().unwrap_or("").to_owned())
    }

    /// Give the dock the keyboard right after the current work, so the
    /// panel is drawn first (moving focus between views takes ~45 ms).
    pub fn dock_focus_soon(&self, window: WindowId) {
        let shared = self.shared.clone();
        post_ui_delayed(0, move || {
            let engine = WebEngine { shared };
            if engine.dock_visible(window) {
                timed("eng:dock_focus", || engine.dock_focus(window));
            }
        });
    }

    pub fn dock_focus(&self, window: WindowId) {
        let label = self
            .shared
            .state()
            .windows
            .get(&window)
            .map(|w| match &w.dock {
                Some((page, _)) => dock_label(&w.label, page),
                None => format!("{}-dock", w.label),
            });
        if let Some(v) = label.and_then(|l| self.view(&l)) {
            let _ = v.set_focus();
        }
    }

    pub fn relayout_overlays(&self, window: WindowId) {
        self.relayout(window);
    }

    /// The page under screen point (`x`, `y`) in physical pixels.
    /// Whether screen point (`x`, `y`) is outside `window`.
    pub fn outside_window(&self, window: WindowId, x: i32, y: i32) -> bool {
        let Some(native) = self.native(window) else {
            return false;
        };
        let (Ok(pos), Ok(size)) = (native.outer_position(), native.outer_size()) else {
            return false;
        };
        let scale = native.scale_factor().unwrap_or(1.0);
        // Drag coordinates come in DIP; the window in pixels.
        let (px, py) = ((f64::from(x) * scale) as i32, (f64::from(y) * scale) as i32);
        let inside = |x: i32, y: i32| {
            x >= pos.x
                && y >= pos.y
                && x < pos.x + size.width as i32
                && y < pos.y + size.height as i32
        };
        !inside(x, y) && !inside(px, py)
    }

    /// Move `window` so its top-left corner is near screen point (`x`, `y`).
    pub fn place_window(&self, window: WindowId, x: i32, y: i32) {
        if let Some(n) = self.native(window) {
            let _ = n.set_position(tauri::PhysicalPosition::new(
                (x - 120).max(0),
                (y - 20).max(0),
            ));
        }
    }

    pub fn tab_at_screen(&self, window: WindowId, x: i32, y: i32) -> Option<TabId> {
        let native = self.native(window)?;
        let origin = native.inner_position().ok()?;
        let scale = native.scale_factor().unwrap_or(1.0);
        let (lx, ly) = (
            f64::from(x - origin.x) / scale,
            f64::from(y - origin.y) / scale,
        );
        let panes = self.panes(window);
        let rects = self.pane_rects(window, &panes);
        panes.iter().zip(rects).find_map(|(t, r)| {
            (lx >= r.x && lx < r.x + r.w && ly >= r.y && ly < r.y + r.h).then_some(*t)
        })
    }

    /// Order the tab views (split panes left to right).
    pub fn order_views(&self, window: WindowId, tabs: &[TabId]) {
        if let Some(w) = self.shared.state().windows.get_mut(&window) {
            w.order = tabs.to_vec();
        }
        self.relayout(window);
    }

    pub fn set_split_grid(&self, window: WindowId, tabs: &[TabId], _sidebar_right: bool) {
        if tabs.len() < 3 {
            return;
        }
        if let Some(w) = self.shared.state().windows.get_mut(&window) {
            w.grid = tabs.to_vec();
            w.order = tabs.to_vec();
        }
        self.relayout(window);
    }

    pub fn clear_split_grid(&self, window: WindowId, sidebar_right: bool) {
        if let Some(w) = self.shared.state().windows.get_mut(&window) {
            w.grid.clear();
        }
        self.set_split_stacked(window, false, sidebar_right);
    }

    pub fn grid_active(&self, window: WindowId) -> bool {
        self.shared
            .state()
            .windows
            .get(&window)
            .is_some_and(|w| !w.grid.is_empty())
    }

    pub fn set_split_stacked(&self, window: WindowId, stacked: bool, _sidebar_right: bool) {
        if let Some(w) = self.shared.state().windows.get_mut(&window) {
            w.split_stacked = stacked;
        }
        self.relayout(window);
    }

    /// Drag split handle `i` to screen point (`x`, `y`) (physical pixels).
    /// Top-left of the window's client area in logical screen pixels
    /// (the unit of JS `screenX`).
    fn logical_origin(&self, window: WindowId) -> Option<(f64, f64)> {
        let native = self.native(window)?;
        let origin = native.inner_position().ok()?;
        let scale = native.scale_factor().unwrap_or(1.0);
        Some((f64::from(origin.x) / scale, f64::from(origin.y) / scale))
    }

    pub fn split_drag(&self, window: WindowId, i: usize, x: i32, y: i32) {
        let Some((ox, oy)) = self.logical_origin(window) else {
            return;
        };
        let (lx, ly) = (f64::from(x) - ox, f64::from(y) - oy);
        let panes = self.panes(window);
        let rects = self.pane_rects(window, &panes);
        if i + 1 >= rects.len() {
            return;
        }
        let stacked = self
            .shared
            .state()
            .windows
            .get(&window)
            .is_some_and(|w| w.split_stacked);
        let (a, b) = (rects[i], rects[i + 1]);
        let (start, end, at) = if stacked {
            (a.y, b.y + b.h, ly)
        } else {
            (a.x, b.x + b.w, lx)
        };
        let pair = end - start - CARD_INSET;
        let first =
            (at - start - CARD_INSET / 2.0).clamp(MIN_PANE, (pair - MIN_PANE).max(MIN_PANE));
        let sizes: Vec<f64> = rects
            .iter()
            .map(|r| if stacked { r.h } else { r.w })
            .collect();
        if let Some(w) = self.shared.state().windows.get_mut(&window) {
            let mut flex = sizes;
            flex[i] = first;
            flex[i + 1] = (pair - first).max(MIN_PANE);
            w.split_flex = flex;
            w.split_key = panes;
        }
        self.relayout(window);
    }

    /// Pane rectangles (x, y, w, h in logical screen pixels) and the visible handle count
    /// (selftest).
    pub fn split_layout_info(&self, window: WindowId) -> (Vec<(i32, i32, i32, i32)>, usize) {
        let (ox, oy) = self.logical_origin(window).unwrap_or_default();
        let panes = self.panes(window);
        let rects = self.pane_rects(window, &panes);
        let label = self
            .shared
            .state()
            .windows
            .get(&window)
            .map(|w| w.label.clone())
            .unwrap_or_default();
        let have = self
            .shared
            .state()
            .windows
            .get(&window)
            .map_or(0, |w| w.splitters);
        let shown = (0..have)
            .filter(|i| {
                self.view(&format!("{label}-sp{i}"))
                    .is_some_and(|v| v.size().is_ok_and(|s| s.width > 1))
                    && i + 1 < rects.len()
            })
            .count();
        (
            rects
                .iter()
                .map(|r| {
                    (
                        (ox + r.x).round() as i32,
                        (oy + r.y).round() as i32,
                        r.w.round() as i32,
                        r.h.round() as i32,
                    )
                })
                .collect(),
            shown,
        )
    }

    pub fn split_reset(&self, window: WindowId) {
        if let Some(w) = self.shared.state().windows.get_mut(&window) {
            w.split_flex = vec![1.0; w.split_key.len()];
        }
        self.relayout(window);
    }

    pub fn place_splitters(&self, window: WindowId) {
        self.relayout(window);
    }

    pub fn set_sidebar_right(&self, window: WindowId, right: bool) {
        if let Some(w) = self.shared.state().windows.get_mut(&window) {
            w.sidebar_right = right;
        }
        self.relayout(window);
    }

    pub fn set_sidebar_visible(&self, window: WindowId, visible: bool) {
        if let Some(w) = self.shared.state().windows.get_mut(&window) {
            w.sidebar_visible = visible;
        }
        self.relayout(window);
    }

    pub fn set_sidebar_width(&self, window: WindowId, width: i32) {
        {
            let mut st = self.shared.state();
            if st.glides.get(&window).is_some_and(|g| g.1 == width) {
                return;
            }
            st.glides.remove(&window);
        }
        self.apply_sidebar_width(window, width);
    }

    fn apply_sidebar_width(&self, window: WindowId, width: i32) {
        if let Some(w) = self.shared.state().windows.get_mut(&window) {
            w.sidebar_width = width.max(0);
        }
        self.relayout(window);
    }

    /// Glide the sidebar to `width` (compact mode opening and closing).
    pub fn animate_sidebar_width(&self, window: WindowId, width: i32) {
        let (from, generation) = {
            let mut st = self.shared.state();
            let Some(from) = st.windows.get(&window).map(|w| w.sidebar_width) else {
                return;
            };
            if st.glides.get(&window).is_some_and(|g| g.1 == width) {
                return;
            }
            if from == width {
                st.glides.remove(&window);
                return;
            }
            let g = st.glides.get(&window).map_or(1, |g| g.0 + 1);
            st.glides.insert(window, (g, width));
            (from, g)
        };
        self.glide_step(window, from, width, std::time::Instant::now(), generation);
    }

    fn glide_step(
        &self,
        window: WindowId,
        from: i32,
        to: i32,
        start: std::time::Instant,
        generation: u64,
    ) {
        if self
            .shared
            .state()
            .glides
            .get(&window)
            .is_none_or(|g| g.0 != generation)
        {
            return;
        }
        let t = (start.elapsed().as_secs_f64() * 1000.0 / SIDEBAR_GLIDE_MS).min(1.0);
        let eased = 1.0 - (1.0 - t).powi(3);
        let w = f64::from(from) + f64::from(to - from) * eased;
        self.apply_sidebar_width(window, w.round() as i32);
        if t >= 1.0 {
            self.shared.state().glides.remove(&window);
            return;
        }
        let shared = self.shared.clone();
        post_ui_delayed(12, move || {
            WebEngine { shared }.glide_step(window, from, to, start, generation);
        });
    }

    /// Compact mode: the sidebar floats over the page.
    pub fn set_sidebar_overlay(&self, window: WindowId, on: bool) {
        if let Some(w) = self.shared.state().windows.get_mut(&window) {
            w.sidebar_overlay = on;
        }
        self.relayout(window);
    }

    pub fn sidebar_floats(&self, window: WindowId) -> bool {
        self.shared
            .state()
            .windows
            .get(&window)
            .is_some_and(|w| w.sidebar_overlay)
    }

    pub fn focus_sidebar(&self, window: WindowId) {
        let label = self
            .shared
            .state()
            .windows
            .get(&window)
            .map(|w| format!("{}-ui", w.label));
        if let Some(v) = label.and_then(|l| self.view(&l)) {
            let _ = v.set_focus();
            // A shortcut's key press is still being handled by the page's
            // view, which keeps focus: take it again once that is over.
            post_ui_delayed(60, move || {
                let _ = v.set_focus();
            });
        }
    }

    /// Focus `tab` now and again a moment later (a new view, or a key
    /// press still being handled elsewhere, can take focus back).
    pub fn focus_tab_soon(&self, tab: TabId) {
        self.focus_tab(tab);
        if let Some(v) = self.tab_view(tab) {
            post_ui_delayed(120, move || {
                let _ = v.set_focus();
            });
        }
    }

    /// Focus `tab` on the next turn of the UI thread (after this switch is
    /// drawn: focusing a web view waits on WebView2).
    pub fn focus_tab_next(&self, tab: TabId) {
        if let Some(v) = self.tab_view(tab) {
            post_ui(move || {
                let _ = v.set_focus();
            });
        }
    }

    pub fn focus_tab(&self, tab: TabId) {
        if let Some(v) = self.tab_view(tab) {
            let _ = v.set_focus();
        }
    }

    pub fn print(&self, tab: TabId) {
        if let Some(v) = self.tab_view(tab) {
            let _ = v.print();
        }
    }

    pub fn window_minimize(&self, window: WindowId) {
        if let Some(n) = self.native(window) {
            let _ = n.minimize();
        }
    }

    pub fn window_toggle_maximize(&self, window: WindowId) {
        if let Some(n) = self.native(window) {
            if n.is_maximized().unwrap_or(false) {
                let _ = n.unmaximize();
            } else {
                let _ = n.maximize();
            }
        }
    }

    pub fn window_is_maximized(&self, window: WindowId) -> bool {
        self.native(window)
            .is_some_and(|n| n.is_maximized().unwrap_or(false))
    }

    pub fn window_center(&self, window: WindowId, width: i32, height: i32) {
        if let Some(n) = self.native(window) {
            let _ = n.set_size(LogicalSize::new(f64::from(width), f64::from(height)));
            let _ = n.center();
        }
    }

    pub fn window_close(&self, window: WindowId) {
        if let Some(n) = self.native(window) {
            let _ = n.close();
        }
    }

    pub fn set_window_title(&self, window: WindowId, title: &str) {
        if let Some(n) = self.native(window) {
            let _ = n.set_title(title);
        }
    }

    pub fn reload(&self, tab: TabId, ignore_cache: bool) -> Result<()> {
        let v = self.tab_view(tab).ok_or(EngineError::TabDiscarded(tab))?;
        if ignore_cache {
            #[cfg(windows)]
            {
                win::devtools(
                    &v,
                    "Page.reload",
                    &json!({"ignoreCache": true}).to_string(),
                    |_| {},
                );
                return Ok(());
            }
        }
        v.reload().map_err(|e| EngineError::Backend(e.to_string()))
    }

    pub fn set_audio_muted(&self, tab: TabId, muted: bool) -> Result<()> {
        if let Some(t) = self.shared.state().tabs.get_mut(&tab) {
            t.muted = muted;
        }
        #[cfg(windows)]
        if let Some(v) = self.tab_view(tab) {
            win::set_muted(&v, muted);
        }
        Ok(())
    }

    /// Choose motion for dsurf's own screens (see [`motion`]); open screens
    /// follow at once.
    pub fn set_motion(&self, on: Option<bool>) {
        let v = match on {
            Some(true) => 1,
            Some(false) => 2,
            None => 0,
        };
        if MOTION.swap(v, Ordering::Relaxed) != v {
            #[cfg(windows)]
            win::motion_changed(self.app());
        }
    }

    /// Memory the tab's page uses, in bytes, as last read (Windows; read
    /// every 20 s while dsurf is in front). Tabs sharing one renderer
    /// process (same site) each get an even share.
    pub fn tab_memory(&self, tab: TabId) -> Option<u64> {
        lock(&self.shared.tab_mem).get(&tab).copied()
    }

    /// The page is playing sound now, whatever makes it (Windows only).
    pub fn is_audible(&self, tab: TabId) -> bool {
        self.shared
            .state()
            .tabs
            .get(&tab)
            .is_some_and(|t| t.audible)
    }

    /// Note that `tab`'s page is in a call (it says so again while it is).
    pub fn set_in_call(&self, tab: TabId, on: bool) {
        if let Some(t) = self.shared.state().tabs.get_mut(&tab) {
            t.in_call = on.then(std::time::Instant::now);
        }
    }

    /// Whether `tab` is in a call, or using the microphone or camera.
    pub fn is_in_call(&self, tab: TabId) -> bool {
        self.shared
            .state()
            .tabs
            .get(&tab)
            .is_some_and(TabRec::calling)
    }

    /// Close `window` even with a call in it (the user said so).
    pub fn window_close_anyway(&self, window: WindowId) {
        {
            let mut st = self.shared.state();
            for t in st.tabs.values_mut().filter(|t| t.window == window) {
                t.in_call = None;
            }
        }
        self.window_close(window);
    }

    pub fn is_audio_muted(&self, tab: TabId) -> bool {
        self.shared.state().tabs.get(&tab).is_some_and(|t| t.muted)
    }

    /// Ask for the permissions sites have in `tab`'s profile: answered with
    /// a `SitePermissions` event.
    pub fn site_permissions(&self, tab: TabId) {
        #[cfg(windows)]
        if let Some(v) = self.tab_view(tab) {
            win::site_permissions(&v, self.shared.clone(), tab);
        }
        #[cfg(not(windows))]
        let _ = tab;
    }

    /// Allow, block or ask again ("ask") for `origin`'s `kind` permission
    /// in `tab`'s profile; a `SitePermissions` event follows.
    pub fn set_site_permission(&self, tab: TabId, origin: &str, kind: &str, state: &str) {
        #[cfg(windows)]
        if let Some(v) = self.tab_view(tab) {
            win::set_site_permission(&v, self.shared.clone(), tab, origin, kind, state);
        }
        #[cfg(not(windows))]
        let _ = (tab, origin, kind, state);
    }

    /// Answer a `DownloadCheck`: keep (save) the program file or drop it.
    pub fn answer_download_check(&self, id: u64, keep: bool) {
        #[cfg(windows)]
        win::answer_save_check(id, keep);
        #[cfg(not(windows))]
        let _ = (id, keep);
    }

    pub fn cancel_download(&self, id: u32) {
        let url = self
            .shared
            .state()
            .downloads
            .get(&id)
            .map(|(_, u)| u.clone());
        #[cfg(windows)]
        if let Some(url) = url
            && win::cancel_download(&url)
        {
            let tab = self.shared.state().downloads.remove(&id).and_then(|d| d.0);
            self.shared.emit(EngineEvent::DownloadUpdated {
                tab,
                id,
                url,
                path: String::new(),
                received: -1,
                total: -1,
                state: "interrupted".into(),
            });
        }
        #[cfg(not(windows))]
        let _ = url;
    }

    /// Pause (or resume) a running download; false if it cannot.
    pub fn pause_download(&self, id: u32, pause: bool) -> bool {
        let url = self
            .shared
            .state()
            .downloads
            .get(&id)
            .map(|(_, u)| u.clone());
        #[cfg(windows)]
        return url.is_some_and(|u| win::pause_download(&u, pause));
        #[cfg(not(windows))]
        {
            let _ = (url, pause);
            false
        }
    }

    pub fn start_download(&self, tab: TabId, url: &str) -> Result<()> {
        validate_url(url)?;
        let v = self.tab_view(tab).ok_or(EngineError::TabDiscarded(tab))?;
        let js = format!(
            "(()=>{{const a=document.createElement('a');a.href={};a.download='';document.body.appendChild(a);a.click();a.remove();}})()",
            serde_json::to_string(url).unwrap_or_default()
        );
        v.eval(js).map_err(|e| EngineError::Backend(e.to_string()))
    }

    pub fn stop(&self, tab: TabId) -> Result<()> {
        let v = self.tab_view(tab).ok_or(EngineError::TabDiscarded(tab))?;
        v.eval("window.stop()")
            .map_err(|e| EngineError::Backend(e.to_string()))
    }

    pub fn set_zoom(&self, tab: TabId, level: f64) -> Result<()> {
        let v = self.tab_view(tab).ok_or(EngineError::TabDiscarded(tab))?;
        // `level` is Chromium's zoom level: factor = 1.2 ^ level.
        let factor = 1.2_f64.powf(level);
        if let Some(t) = self.shared.state().tabs.get_mut(&tab) {
            t.zoom = level;
        }
        v.set_zoom(factor)
            .map_err(|e| EngineError::Backend(e.to_string()))
    }

    pub fn zoom(&self, tab: TabId) -> Result<f64> {
        self.shared
            .state()
            .tabs
            .get(&tab)
            .map(|t| t.zoom)
            .ok_or(EngineError::UnknownTab(tab))
    }

    /// Delete the cookies of `tab`'s profile except those of `keep` sites
    /// (Settings › Privacy › Clear cookies when dsurf closes). `done` runs
    /// with the number deleted (0 where the backend cannot).
    pub fn clear_cookies(
        &self,
        tab: TabId,
        keep: Vec<String>,
        done: impl FnOnce(usize) + Send + 'static,
    ) -> Result<()> {
        let v = self.tab_view(tab).ok_or(EngineError::TabDiscarded(tab))?;
        #[cfg(windows)]
        win::clear_cookies(&v, keep, done);
        #[cfg(not(windows))]
        {
            let _ = (v, keep);
            done(0);
        }
        Ok(())
    }

    /// Delete the cookies of `site` and its subdomains in `tab`'s profile.
    pub fn clear_site_cookies(
        &self,
        tab: TabId,
        site: &str,
        done: impl FnOnce(usize) + Send + 'static,
    ) -> Result<()> {
        let v = self.tab_view(tab).ok_or(EngineError::TabDiscarded(tab))?;
        #[cfg(windows)]
        win::clear_site_cookies(&v, site.to_owned(), done);
        #[cfg(not(windows))]
        {
            let _ = (v, site);
            done(0);
        }
        Ok(())
    }

    /// Every permission `site` was given or refused goes back to "ask".
    pub fn forget_site_permissions(&self, tab: TabId, site: &str) {
        #[cfg(windows)]
        if let Some(v) = self.tab_view(tab) {
            win::forget_site_permissions(&v, self.shared.clone(), tab, site.to_owned());
        }
        #[cfg(not(windows))]
        let _ = (tab, site);
    }

    pub fn show_devtools(&self, tab: TabId) -> Result<()> {
        let v = self.tab_view(tab).ok_or(EngineError::TabDiscarded(tab))?;
        v.open_devtools();
        Ok(())
    }

    /// Find in page (`text` empty: clear).
    pub fn find(&self, tab: TabId, text: &str, forward: bool, find_next: bool) -> Result<()> {
        let v = self.tab_view(tab).ok_or(EngineError::TabDiscarded(tab))?;
        let js = if text.is_empty() {
            "window.getSelection && window.getSelection().removeAllRanges()".to_owned()
        } else {
            let _ = find_next;
            format!(
                "window.find({}, false, {}, true)",
                serde_json::to_string(text).unwrap_or_default(),
                !forward
            )
        };
        v.eval(js).map_err(|e| EngineError::Backend(e.to_string()))
    }

    /// `url` with tracking parameters stripped (Shields).
    fn clean_url(&self, url: &str) -> String {
        self.shared
            .config
            .request_filter
            .as_ref()
            .and_then(|f| f.rewrite_navigation(url))
            .filter(|c| validate_url(c).is_ok())
            .unwrap_or_else(|| url.to_owned())
    }

    fn tab_profile(&self, window: WindowId, opts: TabOptions) -> Result<ProfileId> {
        let st = self.shared.state();
        let w = st
            .windows
            .get(&window)
            .ok_or(EngineError::UnknownWindow(window))?;
        match opts.profile {
            Some(p) if st.profiles.contains_key(&p) => Ok(p),
            Some(p) => Err(EngineError::UnknownProfile(p)),
            None => Ok(w.profile),
        }
    }

    fn move_history(&mut self, tab: TabId, forward: bool) -> Result<bool> {
        let (target, live, discarded) = {
            let st = self.shared.state();
            let t = st.tabs.get(&tab).ok_or(EngineError::UnknownTab(tab))?;
            let target = if forward {
                (t.index + 1 < t.history.len()).then_some(t.index + 1)
            } else {
                t.index.checked_sub(1)
            };
            let Some(target) = target else {
                return Ok(false);
            };
            (
                target,
                target >= t.live_offset && target <= t.live_end,
                t.lifecycle == Lifecycle::Discarded || !t.live,
            )
        };
        if discarded {
            self.recreate_at(tab, target)?;
            return Ok(true);
        }
        if live {
            let v = self.tab_view(tab).ok_or(EngineError::TabDiscarded(tab))?;
            if let Some(t) = self.shared.state().tabs.get_mut(&tab) {
                t.index = target;
                t.pending = Pending::Traverse;
            }
            let _ = v.eval(if forward {
                "history.forward()"
            } else {
                "history.back()"
            });
        } else {
            // Outside what the live view knows (restored history): load
            // it. Loading drops the view's own forward entries.
            let url = {
                let mut st = self.shared.state();
                let t = st.tabs.get_mut(&tab).ok_or(EngineError::UnknownTab(tab))?;
                t.index = target;
                if forward {
                    t.live_end = target;
                } else {
                    t.live_offset = target;
                    t.live_end = target;
                }
                t.pending = Pending::Load;
                t.history[target].url.clone()
            };
            let v = self.tab_view(tab).ok_or(EngineError::TabDiscarded(tab))?;
            let u = Url::parse(&url).map_err(|_| EngineError::InvalidUrl(url.clone()))?;
            v.navigate(u)
                .map_err(|e| EngineError::Backend(e.to_string()))?;
        }
        Ok(true)
    }

    /// Bring a discarded tab back at `history[index]`.
    fn recreate_at(&mut self, tab: TabId, index: usize) -> Result<()> {
        let (url, window, visible) = {
            let mut st = self.shared.state();
            let t = st.tabs.get_mut(&tab).ok_or(EngineError::UnknownTab(tab))?;
            t.index = index;
            t.live_offset = index;
            t.live_end = index;
            t.lifecycle = Lifecycle::Active;
            (t.history[index].url.clone(), t.window, t.visible)
        };
        self.spawn_view(tab, &url)?;
        self.shared.emit(EngineEvent::LifecycleChanged {
            tab,
            lifecycle: Lifecycle::Active,
        });
        let _ = visible;
        self.relayout(window);
        Ok(())
    }

    /// Hide every other non-overlay tab of `window` (a new active tab).
    fn hide_siblings(&self, window: WindowId, keep: TabId) {
        let mut st = self.shared.state();
        let Some(w) = st.windows.get(&window) else {
            return;
        };
        let tabs = w.tabs.clone();
        for t in tabs {
            if t != keep
                && let Some(r) = st.tabs.get_mut(&t)
                && !r.overlay
            {
                r.visible = false;
            }
        }
    }
}

fn dsurf_title() -> &'static str {
    "dsurf"
}

/// Whether this system can draw the glass (Windows 11).
pub fn glass_supported() -> bool {
    #[cfg(windows)]
    {
        win::supports_mica()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Paint the window behind the views: solid, or clear with Mica on top.
fn apply_window_fill(native: &tauri::Window, argb: u32, glass: bool) {
    // Only when it changed: setting the backdrop restarts DWM's glass and
    // repaints the window, and every layout pass came through here.
    thread_local!(static FILLED: std::cell::RefCell<HashMap<String, (u32, bool)>> =
        std::cell::RefCell::new(HashMap::new()));
    let key = native.label().to_owned();
    if FILLED.with(|f| f.borrow_mut().insert(key, (argb, glass)) == Some((argb, glass))) {
        return;
    }
    timed("eng:window_fill", || {
        apply_window_fill_now(native, argb, glass)
    });
}

fn apply_window_fill_now(native: &tauri::Window, argb: u32, glass: bool) {
    #[cfg(windows)]
    {
        // Dark glass unless the window colour is light.
        let (r, g, b) = ((argb >> 16) & 0xFF, (argb >> 8) & 0xFF, argb & 0xFF);
        let dark = r * 299 + g * 587 + b * 114 < 128_000;
        let acrylic = win::supports_acrylic();
        if let Ok(hwnd) = native.hwnd() {
            win::set_glass(hwnd, glass && acrylic, dark);
        }
        if glass {
            let _ = native.set_background_color(Some(Color(0, 0, 0, 0)));
            if !acrylic {
                let _ = apply_mica(native, Some(dark));
            }
            return;
        }
        if !acrylic {
            let _ = clear_mica(native);
        }
    }
    #[cfg(not(windows))]
    let _ = glass;
    let _ = native.set_background_color(Some(argb_color(argb)));
}

fn argb_color(argb: u32) -> Color {
    Color(
        ((argb >> 16) & 0xFF) as u8,
        ((argb >> 8) & 0xFF) as u8,
        (argb & 0xFF) as u8,
        255,
    )
}

/// Bring a child view to the front.
fn raise(view: &tauri::Webview) {
    #[cfg(windows)]
    win::raise(view);
    #[cfg(not(windows))]
    let _ = view;
}

/// A builder for one of dsurf's own views (sidebar, command bar, dock…).
fn ui_builder(
    label: &str,
    url: Url,
    shared: &Arc<Shared>,
    window: WindowId,
    transparent: bool,
) -> WebviewBuilder<Wry> {
    let mut b = WebviewBuilder::new(label, WebviewUrl::External(url))
        .use_https_scheme(true)
        .devtools(true)
        .zoom_hotkeys_enabled(false)
        .data_directory(shared.config.root_cache_path.join("UI"))
        .transparent(transparent);
    if !transparent {
        b = b.background_color(argb_color(start_background()));
    }
    let _ = window;
    #[cfg(windows)]
    {
        let s = shared.clone();
        b = b.on_page_load(move |view, p| {
            if matches!(p.event(), PageLoadEvent::Started) {
                win::attach_ui(&view, s.clone(), window);
            }
        });
    }
    b
}

fn cosmetic_injector(css: &str) -> String {
    let css = serde_json::to_string(css).expect("string serializes");
    format!(
        "(()=>{{const id='__dsurf_shields';const css={css};\
         const put=()=>{{if(document.getElementById(id))return;\
         const st=document.createElement('style');st.id=id;st.textContent=css;\
         (document.head||document.documentElement).appendChild(st);}};\
         put();document.addEventListener('DOMContentLoaded',put,{{once:true}});}})();"
    )
}

fn on_download(shared: &Arc<Shared>, tab: TabId, event: DownloadEvent<'_>) -> bool {
    match event {
        DownloadEvent::Requested { url, destination } => {
            if is_extension_package(url.as_str()) {
                shared.emit(EngineEvent::ExtensionOffered {
                    tab,
                    url: url.to_string(),
                });
                return false;
            }
            let Some(dir) = lock(&shared.download_dir).clone() else {
                return false;
            };
            let name = destination
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .filter(|n| !n.is_empty())
                .or_else(|| {
                    url.path_segments()
                        .and_then(|mut s| s.next_back().map(str::to_owned))
                        .filter(|n| !n.is_empty())
                })
                .unwrap_or_else(|| "download".into());
            let site = {
                let st = shared.state();
                st.tabs
                    .get(&tab)
                    .and_then(|t| Url::parse(&t.history.get(t.index)?.url).ok())
            };
            let site = site.as_ref().unwrap_or(&url);
            let dir = match sort_folder(
                &lock(&shared.download_sort),
                &name,
                site.host_str().unwrap_or(""),
            ) {
                Some(sub) if std::fs::create_dir_all(dir.join(&sub)).is_ok() => dir.join(sub),
                _ => dir,
            };
            let path = unique_path(&dir.join(name));
            *destination = path.clone();
            let id = {
                let mut st = shared.state();
                st.next_download += 1;
                let id = st.next_download;
                st.downloads.insert(id, (Some(tab), url.to_string()));
                id
            };
            shared.emit(EngineEvent::DownloadUpdated {
                tab: Some(tab),
                id,
                url: url.to_string(),
                path: path.to_string_lossy().into_owned(),
                received: 0,
                total: -1,
                state: "in_progress".into(),
            });
            true
        }
        DownloadEvent::Finished { url, path, success } => {
            if is_extension_package(url.as_str()) {
                return true; // cancelled above; no download row
            }
            // Pausing also ends up here; Resume carries on with it.
            #[cfg(windows)]
            if !success && win::download_paused(url.as_str()) {
                return true;
            }
            let id = {
                let mut st = shared.state();
                let id = st
                    .downloads
                    .iter()
                    .find(|(_, (_, u))| *u == url.as_str())
                    .map(|(id, _)| *id);
                if let Some(id) = id {
                    st.downloads.remove(&id);
                }
                id
            };
            let size = path
                .as_ref()
                .and_then(|p| std::fs::metadata(p).ok())
                .map_or(-1, |m| i64::try_from(m.len()).unwrap_or(-1));
            shared.emit(EngineEvent::DownloadUpdated {
                tab: Some(tab),
                id: id.unwrap_or(0),
                url: url.to_string(),
                path: path
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                received: size,
                total: size,
                state: if success { "complete" } else { "interrupted" }.into(),
            });
            true
        }
        _ => true,
    }
}

/// The folder a download goes into: by its kind of file or by its site.
fn sort_folder(how: &str, name: &str, host: &str) -> Option<String> {
    match how {
        "type" => {
            let ext = name.rsplit_once('.').map_or("", |(_, e)| e).to_lowercase();
            Some(
                match ext.as_str() {
                    "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "avif" | "bmp" | "ico"
                    | "heic" | "tif" | "tiff" => "Pictures",
                    "mp4" | "mkv" | "webm" | "mov" | "avi" | "m4v" => "Videos",
                    "mp3" | "wav" | "flac" | "m4a" | "ogg" | "aac" => "Music",
                    "pdf" | "doc" | "docx" | "odt" | "rtf" | "txt" | "md" | "epub" | "ppt"
                    | "pptx" | "odp" => "Documents",
                    "xls" | "xlsx" | "csv" | "ods" | "tsv" => "Sheets",
                    "zip" | "7z" | "rar" | "gz" | "tar" | "xz" | "bz2" | "tgz" => "Archives",
                    "exe" | "msi" | "msix" | "appx" | "apk" | "dmg" | "deb" | "rpm" => "Programs",
                    _ => "Other",
                }
                .to_owned(),
            )
        }
        "site" => {
            let host: String = host
                .trim_start_matches("www.")
                .chars()
                .map(|c| {
                    if c.is_alphanumeric() || matches!(c, '.' | '-') {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            let host = host.trim_matches('.').to_owned();
            (!host.is_empty()).then_some(host)
        }
        _ => None,
    }
}

/// A Chrome extension package download (Web Store update service, its
/// blob host, or a `.crx` file).
fn is_extension_package(url: &str) -> bool {
    let Ok(u) = Url::parse(url) else {
        return false;
    };
    let host = u.host_str().unwrap_or("");
    let path = u.path().to_ascii_lowercase();
    (host == "clients2.google.com" && path.starts_with("/service/update2/crx"))
        || (host == "clients2.googleusercontent.com" && path.starts_with("/crx/"))
        || path.ends_with(".crx")
}

fn unique_path(p: &std::path::Path) -> PathBuf {
    if !p.exists() {
        return p.to_path_buf();
    }
    let stem = p
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = p
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    for i in 1..1000 {
        let c = p.with_file_name(format!("{stem} ({i}){ext}"));
        if !c.exists() {
            return c;
        }
    }
    p.to_path_buf()
}

impl Engine for WebEngine {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            backend: if cfg!(windows) {
                "webview2"
            } else {
                "webkitgtk"
            }
            .into(),
            chromium_version: cfg!(windows).then(engine_version),
            renderer_sandbox: SandboxStatus::Enabled,
            native_discard: false,
            discard_preserves_history: true,
        }
    }

    fn set_event_sink(&mut self, sink: EventSink) {
        *lock(&self.shared.sink) = Some(sink);
        self.shared.flush();
    }

    fn load_profile(&mut self, spec: &ProfileSpec) -> Result<ProfileId> {
        if let Some((id, _)) = self
            .shared
            .state()
            .profiles
            .iter()
            .find(|(_, p)| p.spec == *spec)
        {
            return Ok(*id);
        }
        let data_dir = match &spec.storage {
            ProfileStorage::Persistent { dir_name } => {
                if dir_name.is_empty()
                    || dir_name.contains(['/', '\\'])
                    || dir_name.starts_with('.')
                {
                    return Err(EngineError::Backend(format!(
                        "invalid profile dir {dir_name:?}"
                    )));
                }
                Some(self.shared.config.root_cache_path.join(dir_name))
            }
            ProfileStorage::Ephemeral => None,
        };
        let id = ProfileId(self.next_id());
        self.shared.state().profiles.insert(
            id,
            ProfileRec {
                spec: spec.clone(),
                data_dir,
            },
        );
        self.shared.emit(EngineEvent::ProfileLoaded { profile: id });
        Ok(id)
    }

    fn unload_profile(&mut self, profile: ProfileId) -> Result<()> {
        {
            let mut st = self.shared.state();
            if !st.profiles.contains_key(&profile) {
                return Err(EngineError::UnknownProfile(profile));
            }
            if st.windows.values().any(|w| w.profile == profile) {
                return Err(EngineError::ProfileInUse(profile));
            }
            st.profiles.remove(&profile);
        }
        self.shared.emit(EngineEvent::ProfileUnloaded { profile });
        Ok(())
    }

    fn open_window(&mut self, profile: ProfileId) -> Result<WindowId> {
        if !self.shared.state().profiles.contains_key(&profile) {
            return Err(EngineError::UnknownProfile(profile));
        }
        let id = WindowId(self.next_id());
        let hidden = self.shared.hide_next_window.swap(false, Ordering::SeqCst);
        self.shared.state().windows.insert(
            id,
            WinRec {
                profile,
                label: format!("w{}", id.0),
                tabs: Vec::new(),
                order: Vec::new(),
                sidebar_width: self.shared.config.ui.as_ref().map_or(0, |u| u.width),
                sidebar_visible: self.shared.config.ui.is_some(),
                sidebar_right: false,
                sidebar_overlay: false,
                float_created: false,
                float_visible: false,
                float_shown: None,
                float_height: FLOAT_HEIGHT,
                dock: None,
                dock_visible: false,
                dock_main_page: None,
                topbar: None,
                topbar_visible: false,
                topbar_drop: 0.0,
                topbar_goal: 0.0,
                topbar_glide: 0,
                grid: Vec::new(),
                split_stacked: false,
                split_flex: Vec::new(),
                split_key: Vec::new(),
                splitters: 0,
                background: start_background(),
                hidden,
            },
        );
        if let Err(e) = self.create_window_views(id) {
            self.shared.state().windows.remove(&id);
            return Err(e);
        }
        // A view ready for the first new tab's Start page.
        if self.shared.config.ui.is_some() && !cfg!(test) {
            spare_when_idle(self.shared.clone(), id, profile, true, 3000, 0);
        }
        self.shared.emit(EngineEvent::WindowOpened {
            window: id,
            profile,
        });
        Ok(id)
    }

    fn close_window(&mut self, window: WindowId) -> Result<()> {
        let (tabs, label) = {
            let st = self.shared.state();
            let w = st
                .windows
                .get(&window)
                .ok_or(EngineError::UnknownWindow(window))?;
            (w.tabs.clone(), w.label.clone())
        };
        let mut events = Vec::new();
        for tab in tabs {
            self.drop_view(tab);
            if self.shared.state().tabs.remove(&tab).is_some() {
                events.push(EngineEvent::TabClosed { tab });
            }
        }
        {
            let mut st = self.shared.state();
            st.windows.remove(&window);
            st.spares.retain(|(w, _, _), _| *w != window);
            st.ahead.remove(&window);
            let State {
                spares,
                ahead_views,
                ..
            } = &mut *st;
            ahead_views.retain(|l, _| spares.values().any(|(s, _)| s == l));
        }
        if let Some(n) = self.app().get_window(&label) {
            let _ = n.destroy();
        }
        events.push(EngineEvent::WindowClosed { window });
        self.shared.emit_all(events);
        Ok(())
    }

    fn open_tab(&mut self, window: WindowId, url: &str, opts: TabOptions) -> Result<TabId> {
        validate_url(url)?;
        let clean = self.clean_url(url);
        let url = clean.as_str();
        let profile = self.tab_profile(window, opts)?;
        let tab = TabId(self.next_id());
        let lifecycle = if opts.background {
            Lifecycle::Hidden
        } else {
            Lifecycle::Active
        };
        {
            let mut st = self.shared.state();
            st.tabs.insert(
                tab,
                TabRec {
                    window,
                    profile,
                    ui: opts.ui,
                    lite_mode: opts.lite_mode,
                    overlay: opts.overlay,
                    lifecycle,
                    visible: !opts.background,
                    memory_low: false,
                    audible: false,
                    in_call: None,
                    hidden_at: None,
                    view_label: None,
                    generation: 0,
                    live: false,
                    history: vec![HistoryEntry {
                        url: url.to_owned(),
                        title: String::new(),
                    }],
                    index: 0,
                    live_offset: 0,
                    live_end: 0,
                    pending: Pending::Load,
                    blocked_requests: 0,
                    muted: false,
                    zoom: 0.0,
                    doc_script: None,
                    doc_source: String::new(),
                },
            );
            if let Some(w) = st.windows.get_mut(&window) {
                w.tabs.push(tab);
            }
        }
        if !opts.background && !opts.overlay {
            self.hide_siblings(window, tab);
        }
        if let Some(id) = opts.popup {
            self.shared.state().popups.insert(tab, id);
        }
        self.shared.emit(EngineEvent::TabOpened { tab, window });
        if let Err(e) = self.spawn_view(tab, url) {
            let mut st = self.shared.state();
            st.tabs.remove(&tab);
            if let Some(w) = st.windows.get_mut(&window) {
                w.tabs.retain(|t| *t != tab);
            }
            return Err(e);
        }
        self.relayout(window);
        Ok(tab)
    }

    fn restore_tab(
        &mut self,
        window: WindowId,
        history: Vec<HistoryEntry>,
        index: usize,
        opts: TabOptions,
    ) -> Result<TabId> {
        validate_history(&history, index)?;
        let profile = self.tab_profile(window, opts)?;
        let tab = TabId(self.next_id());
        {
            let mut st = self.shared.state();
            st.tabs.insert(
                tab,
                TabRec {
                    window,
                    profile,
                    ui: opts.ui,
                    lite_mode: opts.lite_mode,
                    overlay: opts.overlay,
                    lifecycle: Lifecycle::Discarded,
                    visible: true,
                    memory_low: false,
                    audible: false,
                    in_call: None,
                    hidden_at: None,
                    view_label: None,
                    generation: 0,
                    live: false,
                    history,
                    index,
                    live_offset: index,
                    live_end: index,
                    pending: Pending::None,
                    blocked_requests: 0,
                    muted: false,
                    zoom: 0.0,
                    doc_script: None,
                    doc_source: String::new(),
                },
            );
            if let Some(w) = st.windows.get_mut(&window) {
                w.tabs.push(tab);
            }
        }
        self.shared.emit(EngineEvent::TabOpened { tab, window });
        Ok(tab)
    }

    fn close_tab(&mut self, tab: TabId) -> Result<()> {
        let window = self
            .shared
            .state()
            .tabs
            .get(&tab)
            .ok_or(EngineError::UnknownTab(tab))?
            .window;
        self.drop_view(tab);
        {
            let mut st = self.shared.state();
            st.tabs.remove(&tab);
            st.devtools_event_tabs.remove(&tab);
            if let Some(w) = st.windows.get_mut(&window) {
                w.tabs.retain(|t| *t != tab);
                w.order.retain(|t| *t != tab);
                w.grid.retain(|t| *t != tab);
            }
        }
        self.shared.emit(EngineEvent::TabClosed { tab });
        self.relayout(window);
        Ok(())
    }

    fn navigate(&mut self, tab: TabId, url: &str) -> Result<()> {
        validate_url(url)?;
        let clean = self.clean_url(url);
        let url = clean.as_str();
        let (discarded, ui) = {
            let st = self.shared.state();
            let t = st.tabs.get(&tab).ok_or(EngineError::UnknownTab(tab))?;
            (t.lifecycle == Lifecycle::Discarded || !t.live, t.ui)
        };
        // A dsurf page tab runs in dsurf's own context: the web opens in a
        // normal tab instead.
        if ui && !ui_host::is_ui_url(url) {
            self.shared.emit(EngineEvent::PopupRequested {
                tab,
                url: url.to_owned(),
                background: false,
                glance: false,
            });
            return Ok(());
        }
        let index = {
            let mut st = self.shared.state();
            let t = st.tabs.get_mut(&tab).expect("checked above");
            t.history.truncate(t.index + 1);
            t.history.push(HistoryEntry {
                url: url.to_owned(),
                title: String::new(),
            });
            t.index = t.history.len() - 1;
            t.live_end = t.index;
            t.pending = Pending::Load;
            t.index
        };
        if discarded {
            return self.recreate_at(tab, index);
        }
        let v = self.tab_view(tab).ok_or(EngineError::TabDiscarded(tab))?;
        let u = Url::parse(url).map_err(|_| EngineError::InvalidUrl(url.to_owned()))?;
        #[cfg(windows)]
        win::prime_doc_script(&v, self.shared.clone(), tab, url);
        v.navigate(u)
            .map_err(|e| EngineError::Backend(e.to_string()))
    }

    fn go_back(&mut self, tab: TabId) -> Result<bool> {
        self.move_history(tab, false)
    }

    fn go_forward(&mut self, tab: TabId) -> Result<bool> {
        self.move_history(tab, true)
    }

    fn set_lifecycle(&mut self, tab: TabId, target: Lifecycle) -> Result<()> {
        let (current, index, window) = {
            let st = self.shared.state();
            let t = st.tabs.get(&tab).ok_or(EngineError::UnknownTab(tab))?;
            (t.lifecycle, t.index, t.window)
        };
        if current == target {
            if target == Lifecycle::Active {
                if let Some(t) = self.shared.state().tabs.get_mut(&tab) {
                    t.visible = true;
                }
                self.relayout(window);
            }
            return Ok(());
        }
        if current == Lifecycle::Discarded {
            if let Some(t) = self.shared.state().tabs.get_mut(&tab) {
                t.visible = target == Lifecycle::Active;
            }
            self.recreate_at(tab, index)?;
            if target == Lifecycle::Active {
                return Ok(());
            }
            return self.set_lifecycle(tab, target);
        }
        #[cfg(windows)]
        let view = self.tab_view(tab);
        match target {
            Lifecycle::Discarded => self.drop_view(tab),
            Lifecycle::Hidden | Lifecycle::Frozen => {
                if let Some(t) = self.shared.state().tabs.get_mut(&tab) {
                    t.visible = false;
                    t.hidden_at.get_or_insert_with(std::time::Instant::now);
                }
                #[cfg(windows)]
                if let Some(v) = &view {
                    // Whatever WebView2 shows before the page paints again
                    // (switching back) is the page's own colour, not white.
                    if current == Lifecycle::Active {
                        win::match_background(v);
                    }
                    // Memory goes low a little later, still hidden: asking
                    // right away made every tab switch wait for WebView2.
                    let (s, v2) = (self.shared.clone(), v.clone());
                    post_ui_delayed(MEMORY_LOW_AFTER_MS, move || {
                        let hidden = s.state().tabs.get_mut(&tab).is_some_and(|t| {
                            // Hidden all along (not shown and hidden again).
                            let long = t.hidden_at.is_some_and(|h| {
                                h.elapsed().as_millis() + 50 >= u128::from(MEMORY_LOW_AFTER_MS)
                            });
                            let go = long
                                && !keep_running()
                                && !t.visible
                                && t.lifecycle != Lifecycle::Active
                                && !t.memory_low;
                            t.memory_low |= go;
                            go
                        });
                        if hidden {
                            win::set_memory_low(&v2, true);
                        }
                    });
                    let state = if target == Lifecycle::Frozen {
                        "frozen"
                    } else {
                        "active"
                    };
                    if current == Lifecycle::Frozen {
                        win::resume(v);
                    }
                    if target == Lifecycle::Frozen || current == Lifecycle::Frozen {
                        let (v2, s2) = (v.clone(), self.shared.clone());
                        let freeze = target == Lifecycle::Frozen;
                        win::devtools(
                            v,
                            "Page.setWebLifecycleState",
                            &json!({"state": state}).to_string(),
                            // Then free its memory too (still hidden and
                            // still meant to be paused).
                            move |_| {
                                let paused = s2.state().tabs.get(&tab).is_some_and(|t| {
                                    !t.visible && t.lifecycle == Lifecycle::Frozen
                                });
                                if freeze && paused {
                                    win::suspend(&v2);
                                }
                            },
                        );
                    }
                }
            }
            Lifecycle::Active => {
                #[cfg(windows)]
                if let Some(v) = &view
                    && self
                        .shared
                        .state()
                        .tabs
                        .get_mut(&tab)
                        .is_some_and(|t| std::mem::take(&mut t.memory_low))
                {
                    win::set_memory_low(v, false);
                }
                #[cfg(windows)]
                if current == Lifecycle::Frozen
                    && let Some(v) = &view
                {
                    win::resume(v);
                    win::devtools(
                        v,
                        "Page.setWebLifecycleState",
                        &json!({"state": "active"}).to_string(),
                        |_| {},
                    );
                }
                if let Some(t) = self.shared.state().tabs.get_mut(&tab) {
                    t.visible = true;
                    t.hidden_at = None;
                }
            }
        }
        if let Some(t) = self.shared.state().tabs.get_mut(&tab) {
            t.lifecycle = target;
        }
        self.shared.emit(EngineEvent::LifecycleChanged {
            tab,
            lifecycle: target,
        });
        self.relayout(window);
        Ok(())
    }

    fn tab_state(&self, tab: TabId) -> Result<TabState> {
        let st = self.shared.state();
        let t = st.tabs.get(&tab).ok_or(EngineError::UnknownTab(tab))?;
        Ok(TabState {
            tab,
            window: t.window,
            profile: t.profile,
            history: t.history.clone(),
            history_index: t.index,
            lifecycle: t.lifecycle,
            lite_mode: t.lite_mode,
            blocked_requests: t.blocked_requests,
        })
    }

    fn extensions(&mut self, tab: TabId, op: Value) -> Result<CallId> {
        #[cfg(windows)]
        {
            let call = CallId(self.next_id());
            let v = self.tab_view(tab).ok_or(EngineError::TabDiscarded(tab))?;
            let shared = self.shared.clone();
            win::extensions(&v, op, move |result| {
                shared.emit(EngineEvent::DevToolsResult { call, tab, result });
            });
            Ok(call)
        }
        #[cfg(not(windows))]
        {
            let _ = (tab, op);
            Err(EngineError::Unsupported("extensions"))
        }
    }

    fn devtools_call(&mut self, tab: TabId, method: &str, params: Value) -> Result<CallId> {
        {
            let st = self.shared.state();
            let t = st.tabs.get(&tab).ok_or(EngineError::UnknownTab(tab))?;
            if t.lifecycle == Lifecycle::Discarded || !t.live {
                return Err(EngineError::TabDiscarded(tab));
            }
        }
        let call = CallId(self.next_id());
        #[cfg(windows)]
        {
            let v = self.tab_view(tab).ok_or(EngineError::TabDiscarded(tab))?;
            let shared = self.shared.clone();
            win::devtools(&v, method, &params.to_string(), move |result| {
                shared.emit(EngineEvent::DevToolsResult { call, tab, result });
            });
            Ok(call)
        }
        #[cfg(not(windows))]
        {
            // No DevTools protocol in WebKitGTK: evaluate scripts directly.
            if method == "Runtime.evaluate"
                && let Some(expr) = params.get("expression").and_then(Value::as_str)
            {
                let v = self.tab_view(tab).ok_or(EngineError::TabDiscarded(tab))?;
                let shared = self.shared.clone();
                let _ = v.eval_with_callback(
                    format!("JSON.stringify((()=>{{ return ({expr}); }})())"),
                    move |out| {
                        let value: Value = serde_json::from_str(&out)
                            .ok()
                            .and_then(|s: Value| {
                                s.as_str().and_then(|s| serde_json::from_str(s).ok())
                            })
                            .unwrap_or(Value::Null);
                        shared.emit(EngineEvent::DevToolsResult {
                            call,
                            tab,
                            result: Ok(json!({"result": {"type": "object", "value": value}})),
                        });
                    },
                );
                return Ok(call);
            }
            let _ = method;
            Err(EngineError::Unsupported("DevTools protocol"))
        }
    }

    fn devtools_events(&mut self, tab: TabId, on: bool) {
        let first = {
            let mut st = self.shared.state();
            if on {
                st.devtools_event_tabs.insert(tab)
            } else {
                st.devtools_event_tabs.remove(&tab);
                false
            }
        };
        #[cfg(windows)]
        if first && let Some(v) = self.tab_view(tab) {
            win::subscribe_devtools_events(&v, self.shared.clone(), tab);
        }
        #[cfg(not(windows))]
        let _ = first;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downloads_find_their_folder() {
        let f = |how, name, host| sort_folder(how, name, host);
        assert_eq!(f("", "a.png", "x.test"), None);
        assert_eq!(f("type", "a.PNG", "x.test").as_deref(), Some("Pictures"));
        assert_eq!(f("type", "a.tar.gz", "").as_deref(), Some("Archives"));
        assert_eq!(f("type", "noext", "").as_deref(), Some("Other"));
        assert_eq!(f("site", "a", "www.x.test").as_deref(), Some("x.test"));
        assert_eq!(f("site", "a", ".."), None);
        assert_eq!(
            f("site", "a", "[::1]").as_deref(),
            Some("_::1_".replace(':', "_").as_str())
        );
    }

    #[test]
    fn the_top_strip_slides_over_the_page() {
        let c = Rect {
            x: 260.0,
            y: 8.0,
            w: 1000.0,
            h: 700.0,
        };
        // Closed: only its lower 8 px show. Open: all of it. Never resized.
        assert_eq!(topbar_rect(c, 8.0, 0.0).y, 8.0 - TOPBAR_FULL);
        assert_eq!(topbar_rect(c, 8.0, 1.0).y, 0.0);
        assert_eq!(topbar_rect(c, 8.0, 0.4).h, TOPBAR_FULL);
        // A little window's title bar stays.
        assert_eq!(topbar_rect(c, 38.0, 0.0).y, 0.0);
        assert_eq!(topbar_rect(c, 38.0, 0.0).h, 38.0);
    }

    #[test]
    fn colors_and_labels() {
        let c = argb_color(0xFF_16_17_1C);
        assert_eq!((c.0, c.1, c.2, c.3), (0x16, 0x17, 0x1C, 255));
        assert!(cosmetic_injector(".ad{display:none}").contains("__dsurf_shields"));
        assert!(ui_host::is_ui_url(&ui_url(WindowId(3), "index.html")));
    }
}
