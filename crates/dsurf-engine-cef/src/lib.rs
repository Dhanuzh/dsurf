//! CEF backend for [`dsurf_engine::Engine`].
//!
//! # Threading
//!
//! Every method must be called on the CEF UI thread (the main thread when
//! `multi_threaded_message_loop` is off, which is how dsurf runs). CEF calls
//! our handlers on the same thread, sometimes synchronously from inside a CEF
//! call we made. To stay re-entrancy safe:
//!
//! - state lives in `Shared::state` and is **never locked across a CEF call**;
//! - events go through a queue and are delivered by [`Shared::flush`], which
//!   uses `try_lock` on the sink so an event raised from inside the sink is
//!   queued instead of deadlocking.
//!
//! # Discard emulation (PLAN.md fork trigger #2)
//!
//! CEF does not expose Chrome's tab discarding. dsurf emulates it by closing
//! the tab's browser and keeping its history in [`TabRec`]. On restore a new
//! browser loads the current entry; entries before it (and after it, until
//! the user navigates) are *virtual*. Moving onto a virtual entry recreates
//! the browser at that entry. The user sees full back/forward history; what
//! is lost is per-entry page state (scroll, form fields), the same trade-off
//! Chrome's discarding makes for most pages.
//!
//! # DevTools
//!
//! Only the in-process channel (`send_dev_tools_message` +
//! `DevToolsMessageObserver`) is used. dsurf never opens
//! `--remote-debugging-port`.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use cef::*;
use dsurf_engine::{
    CallId, Capabilities, Engine, EngineError, EngineEvent, EventSink, FilterDecision,
    HistoryEntry, Lifecycle, ProfileId, ProfileSpec, ProfileStorage, RequestFilter, ResourceKind,
    Result, SandboxStatus, TabId, TabOptions, TabState, WindowId, validate_history, validate_url,
};
use serde_json::{Value, json};

pub mod test_hosts;
pub mod ui_host;

pub use ui_host::UiConfig;

/// A key press offered to [`CefEngineConfig::accelerators`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyPress {
    /// Windows virtual key code (CEF uses these on every platform).
    pub key_code: i32,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    /// Command key on macOS.
    pub meta: bool,
}

/// Maps a key press to a shell command name, or `None` to let the page
/// have it. Called on the UI thread for every key down, so keep it cheap.
pub type Accelerators = Arc<dyn Fn(KeyPress) -> Option<String> + Send + Sync>;

/// Construction options for [`CefEngine`].
#[derive(Clone)]
pub struct CefEngineConfig {
    /// Must equal the `root_cache_path` CEF was initialised with. Persistent
    /// profiles live in `<root>/<dir_name>`: Chrome-style CEF requires profile
    /// directories to be *direct* children of the root, otherwise it silently
    /// falls back to an in-memory profile (cookies and logins not saved).
    pub root_cache_path: PathBuf,
    /// Show Chrome's toolbar (back/forward/omnibox). Off once dsurf's own UI
    /// exists (Phase 3).
    pub chrome_toolbar: bool,
    /// Call `quit_message_loop` when the last window closes (interactive mode).
    pub quit_when_last_window_closes: bool,
    /// Whether CEF was initialised with the sandbox enabled.
    pub sandbox_enabled: bool,
    /// Serve `https://{a,b,c,d}.test/` offline (selftest/evals only).
    pub serve_test_hosts: bool,
    /// Runtime style for windows and tab views. CEF allows only **one**
    /// Chrome-style BrowserView per window, so multi-tab windows and split
    /// view need Alloy style (no Chrome UI, no Chrome extensions). See
    /// docs/spikes for the trade-off.
    pub style: TabStyle,
    /// Network request filter (dsurf Shields). Called on Chromium's IO thread.
    pub request_filter: Option<Arc<dyn RequestFilter>>,
    /// dsurf's own UI (sidebar) in every window. When set, popups become
    /// [`EngineEvent::PopupRequested`] instead of new windows.
    pub ui: Option<UiConfig>,
    /// Browser keyboard shortcuts, reported as [`EngineEvent::Accelerator`].
    pub accelerators: Option<Accelerators>,
    /// Where downloads are saved (`None`: downloads are refused). Can be
    /// changed later with [`CefEngine::set_download_dir`].
    pub download_dir: Option<PathBuf>,
    /// Extra early document script per main-frame navigation (URL → source),
    /// run before the page's own scripts. When set it replaces the built-in
    /// Alt+click Glance hook, so the embedder decides the trigger.
    pub page_hook: Option<PageHook>,
}

/// See [`CefEngineConfig::page_hook`].
pub type PageHook = Arc<dyn Fn(&str) -> String + Send + Sync>;

impl std::fmt::Debug for CefEngineConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CefEngineConfig")
            .field("root_cache_path", &self.root_cache_path)
            .field("chrome_toolbar", &self.chrome_toolbar)
            .field("style", &self.style)
            .field("request_filter", &self.request_filter.is_some())
            .field("ui", &self.ui.is_some())
            .finish_non_exhaustive()
    }
}

/// See [`CefEngineConfig::style`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabStyle {
    Chrome,
    Alloy,
}

impl TabStyle {
    fn runtime(self) -> RuntimeStyle {
        match self {
            TabStyle::Chrome => RuntimeStyle::CHROME,
            TabStyle::Alloy => RuntimeStyle::ALLOY,
        }
    }
}

/// The CEF engine. Cheap to clone; clones share state.
#[derive(Clone)]
pub struct CefEngine {
    shared: Arc<Shared>,
}

impl std::fmt::Debug for CefEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CefEngine").finish_non_exhaustive()
    }
}

struct Shared {
    config: CefEngineConfig,
    state: Mutex<State>,
    events: Mutex<VecDeque<EngineEvent>>,
    sink: Mutex<Option<EventSink>>,
    /// Request context of the UI pages (created with the first window).
    ui_context: Mutex<Option<RequestContext>>,
    /// Running downloads → their control callback (cancel).
    downloads: Mutex<HashMap<u32, DownloadItemCallback>>,
    /// Current download folder (starts as `config.download_dir`).
    download_dir: Mutex<Option<PathBuf>>,
    /// The next window opened starts hidden (the agent window).
    hide_next_window: std::sync::atomic::AtomicBool,
    /// Windows created hidden and not shown yet.
    hidden_windows: Mutex<std::collections::HashSet<WindowId>>,
}

#[derive(Default)]
struct State {
    next_id: u64,
    next_msg_id: i32,
    profiles: HashMap<ProfileId, ProfileRec>,
    windows: BTreeMap<WindowId, WindowRec>,
    tabs: BTreeMap<TabId, TabRec>,
    /// DevTools message id -> (tab, call).
    pending_calls: HashMap<i32, (TabId, CallId)>,
    /// Tabs whose DevTools events are forwarded.
    devtools_event_tabs: HashSet<TabId>,
    /// Pending `Page.addScriptToEvaluateOnNewDocument` replies -> tab.
    doc_script_msgs: HashMap<i32, TabId>,
}

struct ProfileRec {
    spec: ProfileSpec,
    context: RequestContext,
}

struct WindowRec {
    profile: ProfileId,
    window: Option<Window>,
    tabs: Vec<TabId>,
    /// Holds the tab views side by side; hidden views take no space, so
    /// split view is "make several tab views visible".
    content: Panel,
    /// Column holding the optional top bar (bookmarks) above `content`.
    column: Panel,
    /// Top bar view (bookmarks bar) and its height, created on first use.
    topbar: Option<(BrowserView, Arc<std::sync::atomic::AtomicI32>)>,
    /// The UI (sidebar) view, if [`CefEngineConfig::ui`] is set.
    ui_view: Option<BrowserView>,
    /// Floating UI (URL bar / palette) overlay, created on first use.
    float: Option<(BrowserView, OverlayController)>,
    /// Split-grid rows (2×2), present only while the grid is shown.
    grid: Option<(Panel, Panel)>,
    /// Right-docked UI panel (agent chat), created on first use.
    dock: Option<(BrowserView, Arc<std::sync::atomic::AtomicI32>)>,
    /// Page shown in the dock (e.g. `agent.html`).
    dock_page: String,
    /// The dock fills the content area (settings, library); tabs hidden.
    dock_fill: bool,
    sidebar_right: bool,
    /// Current sidebar width in DIP (compact mode shrinks it to an edge).
    sidebar_width: Arc<std::sync::atomic::AtomicI32>,
}

struct TabRec {
    window: WindowId,
    profile: ProfileId,
    lite_mode: bool,
    /// Floating preview tab (Glance): its view lives in an overlay.
    overlay: bool,
    /// Identifier of this tab's early document script (scriptlets + hooks).
    doc_script: Option<String>,
    /// `Page.enable` sent to the current browser.
    page_enabled: bool,
    overlay_controller: Option<OverlayController>,
    blocked_requests: u64,
    lifecycle: Lifecycle,
    /// Bumped whenever the underlying browser is replaced, so callbacks from
    /// a closed browser are ignored.
    generation: u64,
    view: Option<BrowserView>,
    browser: Option<Browser>,
    devtools_registration: Option<Registration>,
    history: Vec<HistoryEntry>,
    index: usize,
    /// `history[live_offset]` is the live browser's first navigation entry.
    live_offset: usize,
    /// Virtual entries after the live browser's entries (only right after a
    /// restore, until the user navigates).
    virtual_forward: Vec<HistoryEntry>,
    /// Browsers that are closing but have not reached `on_before_close` yet,
    /// by generation. CEF Views only completes a close while the view is
    /// still attached, so the (hidden) view is detached in `on_before_close`.
    closing: Vec<(u64, Option<BrowserView>)>,
    /// Browser to create once `closing` drains. Starting a same-site browser
    /// while the old one is still closing makes Chromium reuse the dying
    /// renderer process and the load hangs.
    pending_spawn: Option<(String, bool)>,
}

impl TabRec {
    fn live_len(&self) -> usize {
        self.history.len() - self.live_offset - self.virtual_forward.len()
    }
}

fn s(value: &str) -> CefString {
    CefString::from(value)
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().expect("dsurf-engine-cef state poisoned")
    }

    fn emit_all(&self, events: impl IntoIterator<Item = EngineEvent>) {
        let trace = std::env::var_os("DSURF_TRACE").is_some();
        let events: Vec<_> = events.into_iter().collect();
        if trace {
            for e in &events {
                eprintln!("[dsurf-trace] {e:?}");
            }
        }
        self.events.lock().expect("event queue").extend(events);
        self.flush();
    }

    fn emit(&self, event: EngineEvent) {
        self.emit_all([event]);
    }

    /// Deliver queued events. Re-entrant calls (an event raised while the
    /// sink is running) leave the event queued; the outer loop delivers it.
    fn flush(&self) {
        let Ok(mut sink) = self.sink.try_lock() else {
            return;
        };
        loop {
            let next = self.events.lock().expect("event queue").pop_front();
            match next {
                Some(event) => {
                    if let Some(sink) = sink.as_mut() {
                        sink(event);
                    }
                }
                None => break,
            }
        }
    }
}

impl CefEngine {
    /// Create the engine. Call after CEF's context is initialised, on the UI
    /// thread.
    pub fn new(config: CefEngineConfig) -> Self {
        Self {
            shared: Arc::new(Shared {
                config,
                state: Mutex::new(State::default()),
                events: Mutex::new(VecDeque::new()),
                sink: Mutex::new(None),
                ui_context: Mutex::new(None),
                downloads: Mutex::new(HashMap::new()),
                download_dir: Mutex::new(None),
                hide_next_window: std::sync::atomic::AtomicBool::new(false),
                hidden_windows: Mutex::new(std::collections::HashSet::new()),
            }),
        }
        .with_download_dir()
    }

    fn with_download_dir(self) -> Self {
        *self.shared.download_dir.lock().expect("download dir") =
            self.shared.config.download_dir.clone();
        self
    }

    /// Window colour around the page card and between split panes (space
    /// theme), ARGB.
    pub fn set_window_background(&self, window: WindowId, argb: u32) {
        let parts = {
            let st = self.shared.state();
            st.windows.get(&window).map(|w| {
                (
                    w.window.clone(),
                    w.content.clone(),
                    w.grid.clone(),
                    w.column.clone(),
                )
            })
        };
        let Some((native, content, grid, column)) = parts else {
            return;
        };
        content.set_background_color(argb);
        column.set_background_color(argb);
        if let Some((a, b)) = grid {
            a.set_background_color(argb);
            b.set_background_color(argb);
        }
        if let Some(n) = native {
            n.set_background_color(argb);
        }
    }

    /// Change where new downloads are saved.
    pub fn set_download_dir(&self, dir: PathBuf) {
        *self.shared.download_dir.lock().expect("download dir") = Some(dir);
    }

    /// Native window handle (HWND on Windows), for OS integrations such as
    /// the share sheet.
    pub fn native_window_handle(&self, window: WindowId) -> Option<cef::sys::cef_window_handle_t> {
        let native = self.shared.state().windows.get(&window)?.window.clone()?;
        Some(native.window_handle())
    }

    /// Profile for a new tab: `opts.profile` (must be loaded) or the window's.
    fn tab_profile(&self, window: WindowId, opts: TabOptions) -> Result<ProfileId> {
        let st = self.shared.state();
        let own = st
            .windows
            .get(&window)
            .ok_or(EngineError::UnknownWindow(window))?
            .profile;
        match opts.profile {
            Some(p) if st.profiles.contains_key(&p) => Ok(p),
            Some(p) => Err(EngineError::UnknownProfile(p)),
            None => Ok(own),
        }
    }

    /// Run JavaScript in a window's UI page (no-op without a UI).
    pub fn ui_execute(&self, window: WindowId, script: &str) {
        let view = self
            .shared
            .state()
            .windows
            .get(&window)
            .and_then(|w| w.ui_view.clone());
        if let Some(frame) = view.and_then(|v| v.browser()).and_then(|b| b.main_frame()) {
            frame.execute_java_script(Some(&s(script)), Some(&s("dsurf://ui/push.js")), 0);
        }
    }

    /// Size of the area right of the sidebar: (x offset, width, height).
    /// Area between the sidebar and the docked panel: (x, width, height).
    fn content_area(&self, window: WindowId) -> (i32, i32, i32) {
        let (native, sidebar, right, dock) = {
            let st = self.shared.state();
            let Some(w) = st.windows.get(&window) else {
                return (0, 800, 600);
            };
            let dock = w
                .dock
                .as_ref()
                .filter(|(v, _)| v.is_visible() != 0)
                .map_or(0, |(_, c)| c.load(std::sync::atomic::Ordering::Relaxed));
            (
                w.window.clone(),
                w.sidebar_width.load(std::sync::atomic::Ordering::Relaxed),
                w.sidebar_right,
                dock,
            )
        };
        let size = native.map_or(
            Size {
                width: 1280,
                height: 800,
            },
            |n| n.size(),
        );
        let width = (size.width - sidebar - dock).max(200);
        (if right { 0 } else { sidebar }, width, size.height.max(200))
    }

    fn glance_bounds(&self, window: WindowId) -> Rect {
        let (x, w, h) = self.content_area(window);
        Rect {
            x: x + w * 6 / 100,
            y: h * 5 / 100,
            width: w * 88 / 100,
            height: h * 90 / 100,
        }
    }

    /// Show the floating URL bar / palette (created on first use).
    pub fn float_show(&self, window: WindowId) {
        let (existing, native) = {
            let st = self.shared.state();
            let Some(w) = st.windows.get(&window) else {
                return;
            };
            (w.float.clone(), w.window.clone())
        };
        let Some(native) = native else { return };
        let (x, w, _h) = self.content_area(window);
        let width = w.min(720) - 32;
        let bounds = Rect {
            x: x + (w - width) / 2,
            y: 72,
            width,
            height: 460,
        };
        let (view, controller) = match existing {
            Some(pair) => pair,
            None => {
                let Some(ui) = self.shared.config.ui.clone() else {
                    return;
                };
                let Ok(view) = self.create_float_view(window, &ui) else {
                    return;
                };
                let mut as_view = View::from(&view);
                let Some(c) = native.add_overlay_view(Some(&mut as_view), DockingMode::CUSTOM, 1)
                else {
                    return;
                };
                if let Some(w) = self.shared.state().windows.get_mut(&window) {
                    w.float = Some((view.clone(), c.clone()));
                }
                (view, c)
            }
        };
        controller.set_bounds(Some(&bounds));
        controller.set_visible(1);
        view.request_focus();
        // The overlay's widget may only take keyboard focus once it is
        // shown; ask again on the next turn of the message loop.
        let mut task = FocusView::new(view);
        post_delayed_task(ThreadId::UI, Some(&mut task), 30);
    }

    /// Show the right-docked panel (VS Code-style side panel) at `width`
    /// DIP, loading `https://dsurf.ui/<page>` the first time.
    /// Show the right-docked UI page `page` (`agent.html`, `settings.html`…).
    /// `width <= 0` makes it fill the whole content area (tabs hidden), like
    /// a full-page settings view. Switching pages reuses the view.
    pub fn dock_show(&self, window: WindowId, page: &str, width: i32) {
        let fill = width <= 0;
        let (existing, native, content, old_page) = {
            let st = self.shared.state();
            let Some(w) = st.windows.get(&window) else {
                return;
            };
            (
                w.dock.clone(),
                w.window.clone(),
                w.column.clone(),
                w.dock_page.clone(),
            )
        };
        let Some(native) = native else { return };
        let url = format!("https://{}/{page}?w={}", ui_host::UI_HOST, window.0);
        let view = match existing {
            Some((view, cell)) => {
                cell.store(width.max(0), std::sync::atomic::Ordering::Relaxed);
                if old_page != page
                    && let Some(frame) = view.browser().and_then(|b| b.main_frame())
                {
                    frame.load_url(Some(&s(&url)));
                }
                view.set_visible(1);
                view
            }
            None => {
                let Some(mut context) = self.shared.ui_context.lock().expect("ui context").clone()
                else {
                    return;
                };
                let cell = Arc::new(std::sync::atomic::AtomicI32::new(width.max(0)));
                let mut client = UiClient::new(self.shared.clone(), window, false);
                let mut delegate =
                    UiViewDelegate::new(Arc::clone(&cell), self.shared.config.style.runtime());
                let settings = BrowserSettings {
                    background_color: UI_BACKGROUND,
                    ..Default::default()
                };
                let Some(view) = browser_view_create(
                    Some(&mut client),
                    Some(&s(&url)),
                    Some(&settings),
                    None,
                    Some(&mut context),
                    Some(&mut delegate),
                ) else {
                    return;
                };
                let mut as_view = View::from(&view);
                native.add_child_view(Some(&mut as_view));
                if let Some(w) = self.shared.state().windows.get_mut(&window) {
                    w.dock = Some((view.clone(), cell));
                }
                view
            }
        };
        if let Some(w) = self.shared.state().windows.get_mut(&window) {
            w.dock_page = page.to_owned();
            w.dock_fill = fill;
        }
        // Fill: the content panel (tabs) steps aside and the dock takes its
        // flex; otherwise the dock keeps its preferred width.
        content.set_visible(i32::from(!fill));
        if let Some(layout) = native.get_layout().and_then(|l| l.as_box_layout()) {
            let mut dock_view = View::from(&view);
            let mut content_view = View::from(&content);
            if fill {
                layout.set_flex_for_view(Some(&mut dock_view), 1);
            } else {
                layout.clear_flex_for_view(Some(&mut dock_view));
                layout.set_flex_for_view(Some(&mut content_view), 1);
            }
        }
        view.invalidate_layout();
        native.layout();
        self.relayout_overlays(window);
    }

    /// Open the next window hidden (shown later with [`Self::window_show`]).
    pub fn open_next_window_hidden(&self) {
        self.shared
            .hide_next_window
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }

    /// Show a window opened hidden, and bring it to the front.
    pub fn window_show(&self, window: WindowId) {
        self.shared
            .hidden_windows
            .lock()
            .expect("hidden")
            .remove(&window);
        let native = self
            .shared
            .state()
            .windows
            .get(&window)
            .and_then(|w| w.window.clone());
        if let Some(n) = native {
            n.show();
            n.activate();
        }
    }

    /// Whether `window` is (still) hidden.
    pub fn window_hidden(&self, window: WindowId) -> bool {
        self.shared
            .hidden_windows
            .lock()
            .expect("hidden")
            .contains(&window)
    }

    /// Show a UI page as a bar `height` DIP tall above the tab area (the
    /// bookmarks bar). Switching pages reuses the view.
    pub fn topbar_show(&self, window: WindowId, page: &str, height: i32) {
        let (existing, column, native) = {
            let st = self.shared.state();
            let Some(w) = st.windows.get(&window) else {
                return;
            };
            (w.topbar.clone(), w.column.clone(), w.window.clone())
        };
        let url = format!("https://{}/{page}?w={}", ui_host::UI_HOST, window.0);
        match existing {
            Some((view, cell)) => {
                cell.store(height, std::sync::atomic::Ordering::Relaxed);
                if let Some(frame) = view.browser().and_then(|b| b.main_frame())
                    && !CefString::from(&frame.url()).to_string().contains(page)
                {
                    frame.load_url(Some(&s(&url)));
                }
                view.set_visible(1);
                view.invalidate_layout();
            }
            None => {
                let Some(mut context) = self.shared.ui_context.lock().expect("ui context").clone()
                else {
                    return;
                };
                let cell = Arc::new(std::sync::atomic::AtomicI32::new(height));
                let mut client = UiClient::new(self.shared.clone(), window, false);
                let mut delegate =
                    BarViewDelegate::new(Arc::clone(&cell), self.shared.config.style.runtime());
                let settings = BrowserSettings {
                    background_color: UI_BACKGROUND,
                    ..Default::default()
                };
                let Some(view) = browser_view_create(
                    Some(&mut client),
                    Some(&s(&url)),
                    Some(&settings),
                    None,
                    Some(&mut context),
                    Some(&mut delegate),
                ) else {
                    return;
                };
                let mut as_view = View::from(&view);
                column.add_child_view_at(Some(&mut as_view), 0);
                if let Some(w) = self.shared.state().windows.get_mut(&window) {
                    w.topbar = Some((view, cell));
                }
            }
        }
        column.layout();
        if let Some(n) = native {
            n.layout();
        }
        self.relayout_overlays(window);
    }

    /// Hide the top bar.
    pub fn topbar_hide(&self, window: WindowId) {
        let (bar, column) = {
            let st = self.shared.state();
            let Some(w) = st.windows.get(&window) else {
                return;
            };
            (w.topbar.clone(), w.column.clone())
        };
        if let Some((v, _)) = bar
            && v.is_visible() != 0
        {
            v.set_visible(0);
            column.layout();
            self.relayout_overlays(window);
        }
    }

    /// Whether the top bar is showing.
    pub fn topbar_visible(&self, window: WindowId) -> bool {
        let st = self.shared.state();
        st.windows
            .get(&window)
            .and_then(|w| w.topbar.as_ref())
            .is_some_and(|(v, _)| v.is_visible() != 0)
    }

    /// Run `script` in the top bar page.
    pub fn topbar_execute(&self, window: WindowId, script: &str) {
        let view = self
            .shared
            .state()
            .windows
            .get(&window)
            .and_then(|w| w.topbar.as_ref().map(|(v, _)| v.clone()));
        if let Some(frame) = view.and_then(|v| v.browser()).and_then(|b| b.main_frame()) {
            frame.execute_java_script(Some(&s(script)), Some(&s("dsurf://ui/push.js")), 0);
        }
    }

    /// Page currently loaded in the dock, if it is visible.
    pub fn dock_page(&self, window: WindowId) -> Option<String> {
        let st = self.shared.state();
        let w = st.windows.get(&window)?;
        let (v, _) = w.dock.as_ref()?;
        (v.is_visible() != 0).then(|| w.dock_page.clone())
    }

    pub fn dock_hide(&self, window: WindowId) {
        let (dock, native) = {
            let st = self.shared.state();
            let Some(w) = st.windows.get(&window) else {
                return;
            };
            (w.dock.clone(), w.window.clone())
        };
        if let Some((view, _)) = dock {
            view.set_visible(0);
        }
        let content = {
            let mut st = self.shared.state();
            st.windows.get_mut(&window).map(|w| {
                w.dock_fill = false;
                w.column.clone()
            })
        };
        if let Some(c) = content {
            c.set_visible(1);
        }
        if let Some(n) = native {
            n.layout();
        }
        self.relayout_overlays(window);
    }

    pub fn dock_visible(&self, window: WindowId) -> bool {
        self.shared
            .state()
            .windows
            .get(&window)
            .and_then(|w| w.dock.as_ref().map(|(v, _)| v.is_visible() != 0))
            .unwrap_or(false)
    }

    /// Run JavaScript in the docked panel page.
    pub fn dock_execute(&self, window: WindowId, script: &str) {
        let view = self
            .shared
            .state()
            .windows
            .get(&window)
            .and_then(|w| w.dock.as_ref().map(|(v, _)| v.clone()));
        if let Some(frame) = view.and_then(|v| v.browser()).and_then(|b| b.main_frame()) {
            frame.execute_java_script(Some(&s(script)), Some(&s("dsurf://ui/push.js")), 0);
        }
    }

    /// Give the docked panel keyboard focus.
    pub fn dock_focus(&self, window: WindowId) {
        let view = self
            .shared
            .state()
            .windows
            .get(&window)
            .and_then(|w| w.dock.as_ref().map(|(v, _)| v.clone()));
        if let Some(v) = view {
            v.request_focus();
        }
    }

    /// Fit the floating bar's overlay to its content height.
    pub fn float_resize(&self, window: WindowId, height: i32) {
        let float = self
            .shared
            .state()
            .windows
            .get(&window)
            .and_then(|w| w.float.clone());
        if let Some((_, c)) = float {
            let mut b = c.bounds();
            b.height = height.clamp(60, 600);
            c.set_bounds(Some(&b));
        }
    }

    /// Create the floating bar ahead of time and show it once at 1×1 px:
    /// an overlay only takes keyboard focus reliably after its first show,
    /// so the user's first Ctrl+L must not be that first show.
    pub fn float_prepare(&self, window: WindowId) {
        if self
            .shared
            .state()
            .windows
            .get(&window)
            .is_none_or(|w| w.float.is_some())
        {
            return;
        }
        self.float_show(window);
        let float = self
            .shared
            .state()
            .windows
            .get(&window)
            .and_then(|w| w.float.clone());
        if let Some((_, c)) = float {
            c.set_bounds(Some(&Rect {
                x: 0,
                y: 0,
                width: 1,
                height: 1,
            }));
            let mut task = HideOverlay::new(self.shared.clone(), window, c);
            post_delayed_task(ThreadId::UI, Some(&mut task), 400);
        }
    }

    /// Give the floating bar keyboard focus.
    pub fn float_focus(&self, window: WindowId) {
        let float = self
            .shared
            .state()
            .windows
            .get(&window)
            .and_then(|w| w.float.clone());
        if let Some((view, _)) = float {
            view.request_focus();
            if let Some(host) = view.browser().and_then(|b| b.host()) {
                host.set_focus(1);
            }
        }
    }

    pub fn float_hide(&self, window: WindowId) {
        let float = self
            .shared
            .state()
            .windows
            .get(&window)
            .and_then(|w| w.float.clone());
        if let Some((_, c)) = float {
            c.set_visible(0);
        }
    }

    pub fn float_visible(&self, window: WindowId) -> bool {
        self.shared
            .state()
            .windows
            .get(&window)
            .and_then(|w| w.float.as_ref().map(|(_, c)| c.is_visible() != 0))
            .unwrap_or(false)
    }

    /// Run JavaScript in the floating UI page.
    pub fn float_execute(&self, window: WindowId, script: &str) {
        let view = self
            .shared
            .state()
            .windows
            .get(&window)
            .and_then(|w| w.float.as_ref().map(|(v, _)| v.clone()));
        if let Some(frame) = view.and_then(|v| v.browser()).and_then(|b| b.main_frame()) {
            frame.execute_java_script(Some(&s(script)), Some(&s("dsurf://ui/push.js")), 0);
        }
    }

    /// Re-place overlays after the window or sidebar changed size.
    pub fn relayout_overlays(&self, window: WindowId) {
        let glances: Vec<OverlayController> = {
            let st = self.shared.state();
            st.tabs
                .values()
                .filter(|t| t.window == window)
                .filter_map(|t| t.overlay_controller.clone())
                .collect()
        };
        let b = self.glance_bounds(window);
        for c in glances {
            c.set_bounds(Some(&b));
        }
    }

    fn create_float_view(&self, window: WindowId, ui: &UiConfig) -> Result<BrowserView> {
        let mut context = self
            .shared
            .ui_context
            .lock()
            .expect("ui context")
            .clone()
            .ok_or_else(|| EngineError::Backend("ui request context".into()))?;
        let mut client = UiClient::new(self.shared.clone(), window, false);
        let mut delegate = UiViewDelegate::new(
            Arc::new(std::sync::atomic::AtomicI32::new(ui.width)),
            self.shared.config.style.runtime(),
        );
        let settings = BrowserSettings {
            background_color: 0x00_00_00_00,
            ..Default::default()
        };
        browser_view_create(
            Some(&mut client),
            Some(&s(&format!(
                "https://{}/float.html?w={}",
                ui_host::UI_HOST,
                window.0
            ))),
            Some(&settings),
            None,
            Some(&mut context),
            Some(&mut delegate),
        )
        .ok_or_else(|| EngineError::Backend("float browser_view_create failed".into()))
    }

    /// Put these tabs' views first, in this order (split view panes).
    pub fn order_views(&self, window: WindowId, tabs: &[TabId]) {
        let (content, views) = {
            let st = self.shared.state();
            let Some(w) = st.windows.get(&window) else {
                return;
            };
            let views: Vec<BrowserView> = tabs
                .iter()
                .filter_map(|t| st.tabs.get(t).and_then(|r| r.view.clone()))
                .collect();
            (w.content.clone(), views)
        };
        for (i, view) in views.iter().enumerate() {
            let mut as_view = View::from(view);
            content.reorder_child_view(Some(&mut as_view), i32::try_from(i).unwrap_or(0));
        }
        content.layout();
    }

    /// Show `tabs` (3 or 4) as a 2×2 grid: the first two in the top row,
    /// the rest below. Views move between panels while staying alive.
    pub fn set_split_grid(&self, window: WindowId, tabs: &[TabId], sidebar_right: bool) {
        self.clear_split_grid(window, sidebar_right);
        let (content, views) = {
            let st = self.shared.state();
            let Some(w) = st.windows.get(&window) else {
                return;
            };
            let views: Vec<BrowserView> = tabs
                .iter()
                .filter_map(|t| st.tabs.get(t).and_then(|r| r.view.clone()))
                .collect();
            (w.content.clone(), views)
        };
        if views.len() < 3 {
            return;
        }
        let row_settings = BoxLayoutSettings {
            horizontal: 1,
            between_child_spacing: CARD_INSET,
            cross_axis_alignment: AxisAlignment::STRETCH,
            default_flex: 1,
            ..Default::default()
        };
        let mut delegate_a = ContentPanelDelegate::new();
        let mut delegate_b = ContentPanelDelegate::new();
        let (Some(row_a), Some(row_b)) = (
            panel_create(Some(&mut delegate_a)),
            panel_create(Some(&mut delegate_b)),
        ) else {
            return;
        };
        row_a.set_to_box_layout(Some(&row_settings));
        row_b.set_to_box_layout(Some(&row_settings));
        row_a.set_background_color(UI_BACKGROUND);
        row_b.set_background_color(UI_BACKGROUND);
        let inset = if self.shared.config.ui.is_some() {
            CARD_INSET
        } else {
            0
        };
        let vertical = BoxLayoutSettings {
            horizontal: 0,
            between_child_spacing: CARD_INSET,
            cross_axis_alignment: AxisAlignment::STRETCH,
            default_flex: 1,
            inside_border_insets: Insets {
                top: inset,
                left: if sidebar_right { inset } else { 0 },
                bottom: inset,
                right: if sidebar_right { 0 } else { inset },
            },
            ..Default::default()
        };
        content.set_to_box_layout(Some(&vertical));
        for (i, view) in views.iter().enumerate() {
            let mut as_view = View::from(view);
            content.remove_child_view(Some(&mut as_view));
            let row = if i < 2 { &row_a } else { &row_b };
            row.add_child_view(Some(&mut as_view));
            view.set_visible(1);
        }
        let mut va = View::from(&row_a);
        let mut vb = View::from(&row_b);
        content.add_child_view_at(Some(&mut va), 0);
        content.add_child_view_at(Some(&mut vb), 1);
        if let Some(w) = self.shared.state().windows.get_mut(&window) {
            w.grid = Some((row_a.clone(), row_b.clone()));
        }
        row_a.layout();
        row_b.layout();
        content.layout();
    }

    /// Leave grid mode: views go back into the content panel.
    pub fn clear_split_grid(&self, window: WindowId, sidebar_right: bool) {
        let (content, grid) = {
            let mut st = self.shared.state();
            let Some(w) = st.windows.get_mut(&window) else {
                return;
            };
            (w.content.clone(), w.grid.take())
        };
        let Some((row_a, row_b)) = grid else { return };
        for row in [&row_a, &row_b] {
            while row.child_view_count() > 0 {
                let Some(child) = row.child_view_at(0) else {
                    break;
                };
                let mut child = child;
                row.remove_child_view(Some(&mut child));
                content.add_child_view(Some(&mut child));
            }
            let mut rv = View::from(row);
            content.remove_child_view(Some(&mut rv));
        }
        self.set_split_stacked(window, false, sidebar_right);
    }

    pub fn grid_active(&self, window: WindowId) -> bool {
        self.shared
            .state()
            .windows
            .get(&window)
            .is_some_and(|w| w.grid.is_some())
    }

    /// Arrange split panes side by side (`stacked = false`) or stacked.
    pub fn set_split_stacked(&self, window: WindowId, stacked: bool, sidebar_right: bool) {
        let (content, native) = {
            let st = self.shared.state();
            let Some(w) = st.windows.get(&window) else {
                return;
            };
            (w.content.clone(), w.window.clone())
        };
        let inset = if self.shared.config.ui.is_some() {
            CARD_INSET
        } else {
            0
        };
        let layout = BoxLayoutSettings {
            horizontal: i32::from(!stacked),
            between_child_spacing: CARD_INSET,
            cross_axis_alignment: AxisAlignment::STRETCH,
            default_flex: 1,
            inside_border_insets: Insets {
                top: inset,
                left: if sidebar_right { inset } else { 0 },
                bottom: inset,
                right: if sidebar_right { 0 } else { inset },
            },
            ..Default::default()
        };
        content.set_to_box_layout(Some(&layout));
        content.layout();
        if let Some(n) = native {
            n.layout();
        }
    }

    /// Put the sidebar on the right (`true`) or left edge.
    pub fn set_sidebar_right(&self, window: WindowId, right: bool) {
        let (ui, native) = {
            let st = self.shared.state();
            let Some(w) = st.windows.get(&window) else {
                return;
            };
            (w.ui_view.clone(), w.window.clone())
        };
        if let Some(w) = self.shared.state().windows.get_mut(&window) {
            w.sidebar_right = right;
        }
        if let (Some(ui), Some(native)) = (ui, native) {
            let mut v = View::from(&ui);
            native.reorder_child_view(Some(&mut v), if right { -1 } else { 0 });
            native.layout();
        }
        self.relayout_overlays(window);
    }

    /// Show or hide the sidebar (compact mode).
    pub fn set_sidebar_visible(&self, window: WindowId, visible: bool) {
        let (view, native) = {
            let st = self.shared.state();
            let Some(w) = st.windows.get(&window) else {
                return;
            };
            (w.ui_view.clone(), w.window.clone())
        };
        if let Some(view) = view {
            view.set_visible(i32::from(visible));
        }
        if let Some(native) = native {
            native.layout();
        }
    }

    /// Set the sidebar width (compact mode uses a thin edge strip that the
    /// sidebar page expands on hover).
    pub fn set_sidebar_width(&self, window: WindowId, width: i32) {
        // A glide already heading to this width keeps going; anything else
        // (dragging the edge, a different target) stops it and jumps.
        {
            let mut anims = sidebar_anims();
            if anims.get(&window).is_some_and(|a| a.1 == width) {
                return;
            }
            anims.remove(&window);
        }
        self.apply_sidebar_width(window, width);
    }

    /// Glide the sidebar to `width` (opening, closing, compact peek):
    /// about 14 frames with an ease-out curve instead of a jump.
    pub fn animate_sidebar_width(&self, window: WindowId, width: i32) {
        let from = {
            let st = self.shared.state();
            let Some(w) = st.windows.get(&window) else {
                return;
            };
            w.sidebar_width.load(std::sync::atomic::Ordering::Relaxed)
        };
        let generation = {
            let mut anims = sidebar_anims();
            if anims.get(&window).is_some_and(|a| a.1 == width) {
                return;
            }
            if from == width {
                anims.remove(&window);
                return;
            }
            let g = anims.get(&window).map_or(1, |a| a.0 + 1);
            anims.insert(window, (g, width));
            g
        };
        let mut task = SidebarGlide::new(
            self.shared.clone(),
            window,
            from,
            width,
            std::time::Instant::now(),
            generation,
        );
        post_task(ThreadId::UI, Some(&mut task));
    }

    fn apply_sidebar_width(&self, window: WindowId, width: i32) {
        let (view, native, cell) = {
            let st = self.shared.state();
            let Some(w) = st.windows.get(&window) else {
                return;
            };
            (
                w.ui_view.clone(),
                w.window.clone(),
                Arc::clone(&w.sidebar_width),
            )
        };
        if cell.swap(width, std::sync::atomic::Ordering::Relaxed) == width {
            return;
        }
        if let Some(view) = view {
            view.set_visible(i32::from(width > 0));
            view.invalidate_layout();
        }
        if let Some(native) = native {
            native.layout();
        }
        self.relayout_overlays(window);
    }

    /// Give keyboard focus to the sidebar (e.g. for the address field).
    pub fn focus_sidebar(&self, window: WindowId) {
        let view = self
            .shared
            .state()
            .windows
            .get(&window)
            .and_then(|w| w.ui_view.clone());
        if let Some(view) = view {
            view.request_focus();
        }
    }

    /// Give keyboard focus to a tab's page.
    pub fn focus_tab(&self, tab: TabId) {
        let view = self
            .shared
            .state()
            .tabs
            .get(&tab)
            .and_then(|t| t.view.clone());
        if let Some(view) = view {
            view.request_focus();
        }
    }

    /// Open the print dialog for `tab`.
    pub fn print(&self, tab: TabId) {
        let view = self
            .shared
            .state()
            .tabs
            .get(&tab)
            .and_then(|t| t.view.clone());
        if let Some(host) = view.and_then(|v| v.browser()).and_then(|b| b.host()) {
            host.print();
        }
    }

    pub fn window_minimize(&self, window: WindowId) {
        if let Some(w) = self.native_window(window) {
            w.minimize();
        }
    }

    pub fn window_toggle_maximize(&self, window: WindowId) {
        if let Some(w) = self.native_window(window) {
            if w.is_maximized() != 0 {
                w.restore();
            } else {
                w.maximize();
            }
        }
    }

    pub fn window_is_maximized(&self, window: WindowId) -> bool {
        self.native_window(window)
            .is_some_and(|w| w.is_maximized() != 0)
    }

    /// Close a window as if the user clicked its close button.
    pub fn window_close(&self, window: WindowId) {
        if let Some(w) = self.native_window(window) {
            w.close();
        }
    }

    fn native_window(&self, window: WindowId) -> Option<Window> {
        self.shared
            .state()
            .windows
            .get(&window)
            .and_then(|w| w.window.clone())
    }

    /// Set the native window title.
    pub fn set_window_title(&self, window: WindowId, title: &str) {
        let native = self
            .shared
            .state()
            .windows
            .get(&window)
            .and_then(|w| w.window.clone());
        if let Some(native) = native {
            native.set_title(Some(&s(title)));
        }
    }

    /// Reload the page (`ignore_cache` = hard reload).
    pub fn reload(&self, tab: TabId, ignore_cache: bool) -> Result<()> {
        let browser = self.live_browser(tab)?;
        if ignore_cache {
            browser.reload_ignore_cache();
        } else {
            browser.reload();
        }
        Ok(())
    }

    /// Mute or unmute a tab's audio.
    pub fn set_audio_muted(&self, tab: TabId, muted: bool) -> Result<()> {
        if let Some(host) = self.live_browser(tab)?.host() {
            host.set_audio_muted(i32::from(muted));
        }
        Ok(())
    }

    pub fn is_audio_muted(&self, tab: TabId) -> bool {
        self.live_browser(tab)
            .ok()
            .and_then(|b| b.host())
            .is_some_and(|h| h.is_audio_muted() != 0)
    }

    /// Cancel a running download.
    pub fn cancel_download(&self, id: u32) {
        let cb = self.shared.downloads.lock().expect("downloads").remove(&id);
        if let Some(cb) = cb {
            cb.cancel();
        }
    }

    /// Stop loading.
    pub fn stop(&self, tab: TabId) -> Result<()> {
        self.live_browser(tab)?.stop_load();
        Ok(())
    }

    /// Page zoom level (0 = 100%; each step is 20%).
    pub fn set_zoom(&self, tab: TabId, level: f64) -> Result<()> {
        if let Some(host) = self.live_browser(tab)?.host() {
            host.set_zoom_level(level);
        }
        Ok(())
    }

    pub fn zoom(&self, tab: TabId) -> Result<f64> {
        Ok(self
            .live_browser(tab)?
            .host()
            .map_or(0.0, |h| h.zoom_level()))
    }

    /// Open Chromium DevTools for the tab in a separate window.
    pub fn show_devtools(&self, tab: TabId) -> Result<()> {
        if let Some(host) = self.live_browser(tab)?.host() {
            let info = WindowInfo::default();
            let settings = BrowserSettings::default();
            host.show_dev_tools(Some(&info), None, Some(&settings), None);
        }
        Ok(())
    }

    /// Find in page; empty `text` stops.
    pub fn find(&self, tab: TabId, text: &str, forward: bool, find_next: bool) -> Result<()> {
        if let Some(host) = self.live_browser(tab)?.host() {
            if text.is_empty() {
                host.stop_finding(1);
            } else {
                host.find(Some(&s(text)), i32::from(forward), 0, i32::from(find_next));
            }
        }
        Ok(())
    }

    fn create_ui_view(
        &self,
        window: WindowId,
        ui: &UiConfig,
        width: Arc<std::sync::atomic::AtomicI32>,
    ) -> Result<BrowserView> {
        let mut context = {
            let mut slot = self.shared.ui_context.lock().expect("ui context");
            if slot.is_none() {
                *slot = ui_host::create_context(ui);
            }
            slot.clone()
                .ok_or_else(|| EngineError::Backend("ui request context".into()))?
        };
        let mut client = UiClient::new(self.shared.clone(), window, true);
        let mut delegate = UiViewDelegate::new(width, self.shared.config.style.runtime());
        let settings = BrowserSettings {
            background_color: UI_BACKGROUND,
            ..Default::default()
        };
        browser_view_create(
            Some(&mut client),
            Some(&s(&ui_host::ui_url(window))),
            Some(&settings),
            None,
            Some(&mut context),
            Some(&mut delegate),
        )
        .ok_or_else(|| EngineError::Backend("ui browser_view_create failed".into()))
    }

    fn next_id(&self) -> u64 {
        let mut st = self.shared.state();
        st.next_id += 1;
        st.next_id
    }

    /// Create a browser view for `tab` at `url` and attach it to its window.
    fn spawn_browser(&self, tab: TabId, url: &str, visible: bool) -> Result<()> {
        self.spawn_browser_attempt(tab, url, visible, 0)
    }

    fn spawn_browser_attempt(
        &self,
        tab: TabId,
        url: &str,
        visible: bool,
        attempt: u32,
    ) -> Result<()> {
        trace(&format!("spawn_browser {tab} {url} visible={visible}"));
        let (window_id, generation, mut context) = {
            let mut st = self.shared.state();
            let rec = st.tabs.get_mut(&tab).ok_or(EngineError::UnknownTab(tab))?;
            rec.generation += 1;
            let (window_id, generation, profile) = (rec.window, rec.generation, rec.profile);
            let context = st
                .profiles
                .get(&profile)
                .map(|p| p.context.clone())
                .ok_or(EngineError::UnknownProfile(profile))?;
            (window_id, generation, context)
        };

        let mut client = TabClient::new(self.shared.clone(), tab, generation);
        let mut delegate = TabViewDelegate::new(
            if self.shared.config.chrome_toolbar {
                ChromeToolbarType::NORMAL
            } else {
                ChromeToolbarType::NONE
            },
            self.shared.config.style.runtime(),
        );
        let Some(view) = browser_view_create(
            Some(&mut client),
            Some(&s(url)),
            Some(&BrowserSettings::default()),
            None,
            Some(&mut context),
            Some(&mut delegate),
        ) else {
            // A just-created persistent request context initialises
            // asynchronously and refuses browsers until it is ready. Retry
            // shortly instead of failing the tab.
            if attempt < SPAWN_RETRIES {
                trace(&format!(
                    "spawn_browser {tab}: context not ready, retry {attempt}"
                ));
                let mut task = RetrySpawn::new(
                    self.shared.clone(),
                    tab,
                    generation,
                    url.to_owned(),
                    visible,
                    attempt + 1,
                );
                post_delayed_task(ThreadId::UI, Some(&mut task), 50);
                return Ok(());
            }
            return Err(EngineError::Backend("browser_view_create failed".into()));
        };

        let (content, overlay, native) = {
            let mut st = self.shared.state();
            let overlay = st.tabs.get_mut(&tab).map(|rec| {
                rec.view = Some(view.clone());
                rec.overlay
            });
            let w = st
                .windows
                .get(&window_id)
                .ok_or(EngineError::UnknownWindow(window_id))?;
            (
                w.content.clone(),
                overlay.unwrap_or(false),
                w.window.clone(),
            )
        };
        let mut as_view = View::from(&view);
        if overlay && let Some(native) = native {
            let controller = native.add_overlay_view(Some(&mut as_view), DockingMode::CUSTOM, 1);
            if let Some(c) = &controller {
                c.set_bounds(Some(&self.glance_bounds(window_id)));
                c.set_visible(1);
            }
            if let Some(rec) = self.shared.state().tabs.get_mut(&tab) {
                rec.overlay_controller = controller;
            }
            view.request_focus();
            return Ok(());
        }
        content.add_child_view(Some(&mut as_view));
        view.set_visible(i32::from(visible));
        content.layout();
        Ok(())
    }

    /// Close a tab's live browser (if any) and detach its view.
    fn drop_browser(&self, tab: TabId) {
        let (view, browser, window, overlay_controller) = {
            let mut st = self.shared.state();
            let Some(rec) = st.tabs.get_mut(&tab) else {
                return;
            };
            let view = rec.view.take();
            let browser = rec.browser.take();
            let overlay_controller = rec.overlay_controller.take();
            if browser.is_some() {
                rec.closing.push((rec.generation, None));
            }
            rec.generation += 1;
            rec.devtools_registration = None;
            let wid = rec.window;
            let window = st.windows.get(&wid).map(|w| w.content.clone());
            (view, browser, window, overlay_controller)
        };
        if let Some(c) = overlay_controller {
            // Overlay tab: destroying the overlay drops its view and browser.
            drop(browser);
            drop(view);
            c.destroy();
            return;
        }
        trace(&format!(
            "drop_browser {tab} browser={} view={}",
            browser.is_some(),
            view.is_some()
        ));
        match (browser, view) {
            (Some(browser), Some(view)) => {
                // In CEF Views the browser is destroyed with its BrowserView:
                // detach the view and drop every reference. Calling
                // close_browser here instead leaves it waiting for the window.
                drop(browser);
                if let Some(window) = window {
                    detach_view(&view, &window);
                }
            }
            (None, Some(view)) => {
                // Browser never got created: just detach.
                if let Some(window) = window {
                    detach_view(&view, &window);
                }
            }
            (Some(browser), None) => {
                if let Some(host) = browser.host() {
                    host.close_browser(1);
                }
            }
            (None, None) => {}
        }
    }

    /// Replace the tab's browser with a new one at history entry `index`.
    fn recreate_at(&self, tab: TabId, index: usize) -> Result<()> {
        let was_discarded;
        let url;
        {
            let mut st = self.shared.state();
            let rec = st.tabs.get_mut(&tab).ok_or(EngineError::UnknownTab(tab))?;
            was_discarded = rec.lifecycle == Lifecycle::Discarded;
            rec.index = index;
            rec.live_offset = index;
            rec.virtual_forward = rec.history[index + 1..].to_vec();
            rec.lifecycle = Lifecycle::Active;
            url = rec.history[index].url.clone();
        }
        self.drop_browser(tab);
        let deferred = {
            let mut st = self.shared.state();
            let rec = st.tabs.get_mut(&tab).ok_or(EngineError::UnknownTab(tab))?;
            if rec.closing.is_empty() {
                false
            } else {
                rec.pending_spawn = Some((url.clone(), true));
                true
            }
        };
        if !deferred {
            self.spawn_browser(tab, &url, true)?;
        }
        if was_discarded {
            self.shared.emit(EngineEvent::LifecycleChanged {
                tab,
                lifecycle: Lifecycle::Active,
            });
        }
        Ok(())
    }

    fn live_browser(&self, tab: TabId) -> Result<Browser> {
        let st = self.shared.state();
        let rec = st.tabs.get(&tab).ok_or(EngineError::UnknownTab(tab))?;
        if rec.lifecycle == Lifecycle::Discarded {
            return Err(EngineError::TabDiscarded(tab));
        }
        rec.browser
            .clone()
            .ok_or_else(|| EngineError::Backend(format!("{tab}: browser not created yet")))
    }

    /// Send a DevTools command. When `call` is given, the reply is reported
    /// as an event. The pending entry is registered *before* sending because
    /// CEF may deliver the reply synchronously inside the send.
    fn send_devtools(
        &self,
        tab: TabId,
        method: &str,
        params: Value,
        call: Option<CallId>,
    ) -> Result<i32> {
        let browser = self.live_browser(tab)?;
        let id = {
            let mut st = self.shared.state();
            st.next_msg_id += 1;
            let id = st.next_msg_id;
            if let Some(call) = call {
                st.pending_calls.insert(id, (tab, call));
            }
            id
        };
        let message = json!({ "id": id, "method": method, "params": params }).to_string();
        let host = browser
            .host()
            .ok_or_else(|| EngineError::Backend("browser has no host".into()))?;
        if host.send_dev_tools_message(Some(message.as_bytes())) == 0 {
            self.shared.state().pending_calls.remove(&id);
            return Err(EngineError::Backend(format!("DevTools rejected {method}")));
        }
        Ok(id)
    }

    /// Register `source` to run in every new document of `tab` before the
    /// page's own scripts (replacing the previous registration).
    fn set_doc_script(&self, tab: TabId, source: &str) {
        let old = self
            .shared
            .state()
            .tabs
            .get_mut(&tab)
            .and_then(|t| t.doc_script.take());
        if let Some(id) = old {
            let _ = self.send_devtools(
                tab,
                "Page.removeScriptToEvaluateOnNewDocument",
                json!({ "identifier": id }),
                None,
            );
        }
        if source.is_empty() {
            return;
        }
        // New-document scripts only run while the Page domain is enabled
        // (once per browser).
        let needs_enable = self
            .shared
            .state()
            .tabs
            .get_mut(&tab)
            .is_some_and(|t| !std::mem::replace(&mut t.page_enabled, true));
        if needs_enable {
            let _ = self.send_devtools(tab, "Page.enable", json!({}), None);
        }
        match self.send_devtools(
            tab,
            "Page.addScriptToEvaluateOnNewDocument",
            json!({ "source": source }),
            None,
        ) {
            Ok(msg) => {
                self.shared.state().doc_script_msgs.insert(msg, tab);
            }
            Err(e) => trace(&format!("doc script for {tab} not sent: {e}")),
        }
    }

    fn move_history(&self, tab: TabId, forward: bool) -> Result<bool> {
        let (target, inside_live, discarded) = {
            let st = self.shared.state();
            let rec = st.tabs.get(&tab).ok_or(EngineError::UnknownTab(tab))?;
            let target = if forward {
                if rec.index + 1 >= rec.history.len() {
                    return Ok(false);
                }
                rec.index + 1
            } else {
                if rec.index == 0 {
                    return Ok(false);
                }
                rec.index - 1
            };
            let inside = target >= rec.live_offset && target < rec.live_offset + rec.live_len();
            (target, inside, rec.lifecycle == Lifecycle::Discarded)
        };
        if inside_live && !discarded {
            let browser = self.live_browser(tab)?;
            if forward {
                browser.go_forward();
            } else {
                browser.go_back();
            }
        } else {
            self.recreate_at(tab, target)?;
        }
        Ok(true)
    }
}

impl Engine for CefEngine {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            backend: "cef".into(),
            chromium_version: None,
            renderer_sandbox: if self.shared.config.sandbox_enabled {
                SandboxStatus::Enabled
            } else {
                SandboxStatus::Disabled
            },
            native_discard: false,
            discard_preserves_history: true,
        }
    }

    fn set_event_sink(&mut self, sink: EventSink) {
        *self.shared.sink.lock().expect("sink") = Some(sink);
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
        let cache_path = match &spec.storage {
            ProfileStorage::Persistent { dir_name } => {
                if dir_name.is_empty()
                    || dir_name.contains(['/', '\\'])
                    || dir_name.starts_with('.')
                {
                    return Err(EngineError::Backend(format!(
                        "invalid profile dir {dir_name:?}"
                    )));
                }
                self.shared
                    .config
                    .root_cache_path
                    .join(dir_name)
                    .to_string_lossy()
                    .into_owned()
            }
            ProfileStorage::Ephemeral => String::new(),
        };
        let settings = RequestContextSettings {
            cache_path: s(&cache_path),
            persist_session_cookies: i32::from(!cache_path.is_empty()),
            ..Default::default()
        };
        let context = request_context_create_context(Some(&settings), None)
            .ok_or_else(|| EngineError::Backend("request_context_create_context failed".into()))?;
        if self.shared.config.serve_test_hosts {
            test_hosts::register(&context);
        }
        let id = ProfileId(self.next_id());
        self.shared.state().profiles.insert(
            id,
            ProfileRec {
                spec: spec.clone(),
                context,
            },
        );
        self.shared.emit(EngineEvent::ProfileLoaded { profile: id });
        Ok(id)
    }

    fn unload_profile(&mut self, profile: ProfileId) -> Result<()> {
        let removed = {
            let mut st = self.shared.state();
            if !st.profiles.contains_key(&profile) {
                return Err(EngineError::UnknownProfile(profile));
            }
            if st.windows.values().any(|w| w.profile == profile) {
                return Err(EngineError::ProfileInUse(profile));
            }
            st.profiles.remove(&profile)
        };
        drop(removed); // releases the RequestContext outside the lock
        self.shared.emit(EngineEvent::ProfileUnloaded { profile });
        Ok(())
    }

    fn open_window(&mut self, profile: ProfileId) -> Result<WindowId> {
        if !self.shared.state().profiles.contains_key(&profile) {
            return Err(EngineError::UnknownProfile(profile));
        }
        let id = WindowId(self.next_id());
        let mut panel_delegate = ContentPanelDelegate::new();
        let content = panel_create(Some(&mut panel_delegate))
            .ok_or_else(|| EngineError::Backend("panel_create failed".into()))?;
        // With dsurf's UI the page area floats as an inset card (Zen look).
        let inset = if self.shared.config.ui.is_some() {
            CARD_INSET
        } else {
            0
        };
        let layout = BoxLayoutSettings {
            horizontal: 1,
            between_child_spacing: CARD_INSET,
            cross_axis_alignment: AxisAlignment::STRETCH,
            default_flex: 1,
            inside_border_insets: Insets {
                top: inset,
                left: 0,
                bottom: inset,
                right: inset,
            },
            ..Default::default()
        };
        content.set_to_box_layout(Some(&layout));
        if inset > 0 {
            content.set_background_color(UI_BACKGROUND);
        }
        let mut column_delegate = ContentPanelDelegate::new();
        let column = panel_create(Some(&mut column_delegate))
            .ok_or_else(|| EngineError::Backend("panel_create failed".into()))?;
        let column_layout = column.set_to_box_layout(Some(&BoxLayoutSettings {
            horizontal: 0,
            cross_axis_alignment: AxisAlignment::STRETCH,
            ..Default::default()
        }));
        {
            let mut cv = View::from(&content);
            column.add_child_view(Some(&mut cv));
            if let Some(l) = column_layout {
                l.set_flex_for_view(Some(&mut cv), 1);
            }
        }
        if inset > 0 {
            column.set_background_color(UI_BACKGROUND);
        }
        let sidebar_width = Arc::new(std::sync::atomic::AtomicI32::new(
            self.shared.config.ui.as_ref().map_or(0, |u| u.width),
        ));
        let ui_view = match &self.shared.config.ui {
            Some(ui) => Some(self.create_ui_view(id, ui, Arc::clone(&sidebar_width))?),
            None => None,
        };
        self.shared.state().windows.insert(
            id,
            WindowRec {
                profile,
                window: None,
                tabs: Vec::new(),
                content,
                column,
                topbar: None,
                ui_view,
                sidebar_width,
                float: None,
                grid: None,
                dock: None,
                dock_page: String::new(),
                dock_fill: false,
                sidebar_right: false,
            },
        );
        if self
            .shared
            .hide_next_window
            .swap(false, std::sync::atomic::Ordering::SeqCst)
        {
            self.shared
                .hidden_windows
                .lock()
                .expect("hidden")
                .insert(id);
        }
        let mut delegate = DsurfWindowDelegate::new(self.shared.clone(), id);
        let window = window_create_top_level(Some(&mut delegate));
        if let Some(window) = window
            && let Some(rec) = self.shared.state().windows.get_mut(&id)
            && rec.window.is_none()
        {
            rec.window = Some(window);
        }
        self.shared.emit(EngineEvent::WindowOpened {
            window: id,
            profile,
        });
        Ok(id)
    }

    fn close_window(&mut self, window: WindowId) -> Result<()> {
        let (tabs, native) = {
            let mut st = self.shared.state();
            let rec = st
                .windows
                .remove(&window)
                .ok_or(EngineError::UnknownWindow(window))?;
            (rec.tabs, rec.window)
        };
        let mut events = Vec::new();
        for tab in tabs {
            self.drop_browser(tab);
            if self.shared.state().tabs.remove(&tab).is_some() {
                events.push(EngineEvent::TabClosed { tab });
            }
        }
        if let Some(native) = native {
            native.close();
        }
        events.push(EngineEvent::WindowClosed { window });
        self.shared.emit_all(events);
        Ok(())
    }

    fn open_tab(&mut self, window: WindowId, url: &str, opts: TabOptions) -> Result<TabId> {
        validate_url(url)?;
        let profile = self.tab_profile(window, opts)?;
        let tab = TabId(self.next_id());
        let lifecycle = if opts.background {
            Lifecycle::Hidden
        } else {
            Lifecycle::Active
        };
        let others: Vec<BrowserView> = {
            let mut st = self.shared.state();
            st.tabs.insert(
                tab,
                TabRec {
                    window,
                    profile,
                    lite_mode: opts.lite_mode,
                    overlay: opts.overlay,
                    doc_script: None,
                    page_enabled: false,
                    overlay_controller: None,
                    blocked_requests: 0,
                    lifecycle,
                    generation: 0,
                    view: None,
                    browser: None,
                    devtools_registration: None,
                    history: vec![HistoryEntry {
                        url: url.to_owned(),
                        title: String::new(),
                    }],
                    index: 0,
                    live_offset: 0,
                    virtual_forward: Vec::new(),
                    closing: Vec::new(),
                    pending_spawn: None,
                },
            );
            let wrec = st.windows.get_mut(&window).expect("checked above");
            let siblings = wrec.tabs.clone();
            wrec.tabs.push(tab);
            if opts.background || opts.overlay {
                Vec::new()
            } else {
                siblings
                    .iter()
                    .filter_map(|t| st.tabs.get(t).and_then(|r| r.view.clone()))
                    .collect()
            }
        };
        // A foreground tab hides its siblings (one visible tab per window until
        // split view lands in Phase 3).
        for view in others {
            view.set_visible(0);
        }
        self.shared.emit(EngineEvent::TabOpened { tab, window });
        if let Err(e) = self.spawn_browser(tab, url, !opts.background) {
            self.shared.state().tabs.remove(&tab);
            return Err(e);
        }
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
                    lite_mode: opts.lite_mode,
                    overlay: opts.overlay,
                    doc_script: None,
                    page_enabled: false,
                    overlay_controller: None,
                    blocked_requests: 0,
                    lifecycle: Lifecycle::Discarded,
                    generation: 0,
                    view: None,
                    browser: None,
                    devtools_registration: None,
                    history,
                    index,
                    live_offset: index,
                    virtual_forward: Vec::new(),
                    closing: Vec::new(),
                    pending_spawn: None,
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
        self.drop_browser(tab);
        {
            let mut st = self.shared.state();
            st.tabs.remove(&tab);
            if let Some(w) = st.windows.get_mut(&window) {
                w.tabs.retain(|t| *t != tab);
            }
        }
        self.shared.emit(EngineEvent::TabClosed { tab });
        Ok(())
    }

    fn navigate(&mut self, tab: TabId, url: &str) -> Result<()> {
        let discarded = self
            .shared
            .state()
            .tabs
            .get(&tab)
            .ok_or(EngineError::UnknownTab(tab))?
            .lifecycle
            == Lifecycle::Discarded;
        validate_url(url)?;
        if discarded {
            // Restore straight onto the new URL: history = [..=current, url].
            let index = {
                let mut st = self.shared.state();
                let rec = st.tabs.get_mut(&tab).expect("checked above");
                rec.history.truncate(rec.index + 1);
                rec.history.push(HistoryEntry {
                    url: url.to_owned(),
                    title: String::new(),
                });
                rec.history.len() - 1
            };
            return self.recreate_at(tab, index);
        }
        let browser = self.live_browser(tab)?;
        let frame = browser
            .main_frame()
            .ok_or_else(|| EngineError::Backend("no main frame".into()))?;
        frame.load_url(Some(&s(url)));
        Ok(())
    }

    fn go_back(&mut self, tab: TabId) -> Result<bool> {
        self.move_history(tab, false)
    }

    fn go_forward(&mut self, tab: TabId) -> Result<bool> {
        self.move_history(tab, true)
    }

    fn set_lifecycle(&mut self, tab: TabId, target: Lifecycle) -> Result<()> {
        let (current, index, view) = {
            let st = self.shared.state();
            let rec = st.tabs.get(&tab).ok_or(EngineError::UnknownTab(tab))?;
            (rec.lifecycle, rec.index, rec.view.clone())
        };
        if current == target {
            return Ok(());
        }
        if current == Lifecycle::Discarded {
            self.recreate_at(tab, index)?;
            if target == Lifecycle::Active {
                return Ok(());
            }
            return self.set_lifecycle(tab, target);
        }
        match target {
            Lifecycle::Discarded => {
                self.drop_browser(tab);
            }
            Lifecycle::Hidden => {
                if let Some(view) = &view {
                    view.set_visible(0);
                }
                if current == Lifecycle::Frozen {
                    self.send_devtools(
                        tab,
                        "Page.setWebLifecycleState",
                        json!({"state": "active"}),
                        None,
                    )?;
                }
            }
            Lifecycle::Frozen => {
                if let Some(view) = &view {
                    view.set_visible(0);
                }
                self.send_devtools(
                    tab,
                    "Page.setWebLifecycleState",
                    json!({"state": "frozen"}),
                    None,
                )?;
            }
            Lifecycle::Active => {
                if current == Lifecycle::Frozen {
                    self.send_devtools(
                        tab,
                        "Page.setWebLifecycleState",
                        json!({"state": "active"}),
                        None,
                    )?;
                }
                if let Some(view) = &view {
                    view.set_visible(1);
                }
            }
        }
        if let Some(rec) = self.shared.state().tabs.get_mut(&tab) {
            rec.lifecycle = target;
        }
        self.shared.emit(EngineEvent::LifecycleChanged {
            tab,
            lifecycle: target,
        });
        Ok(())
    }

    fn tab_state(&self, tab: TabId) -> Result<TabState> {
        let st = self.shared.state();
        let rec = st.tabs.get(&tab).ok_or(EngineError::UnknownTab(tab))?;
        Ok(TabState {
            tab,
            window: rec.window,
            profile: rec.profile,
            history: rec.history.clone(),
            history_index: rec.index,
            lifecycle: rec.lifecycle,
            lite_mode: rec.lite_mode,
            blocked_requests: rec.blocked_requests,
        })
    }

    fn devtools_call(&mut self, tab: TabId, method: &str, params: Value) -> Result<CallId> {
        let call = CallId(self.next_id());
        self.send_devtools(tab, method, params, Some(call))?;
        Ok(call)
    }

    fn devtools_events(&mut self, tab: TabId, on: bool) {
        let mut st = self.shared.state();
        if on {
            st.devtools_event_tabs.insert(tab);
        } else {
            st.devtools_event_tabs.remove(&tab);
        }
    }
}

// ---------------------------------------------------------------------------
// CEF callbacks
// ---------------------------------------------------------------------------

/// Called on every main-frame commit: rebuild the tab's history from the live
/// browser's navigation entries plus dsurf's virtual entries.
fn sync_history(shared: &Arc<Shared>, tab: TabId, generation: u64, browser: &Browser) {
    let entries = Arc::new(Mutex::new(Vec::<(String, String, bool)>::new()));
    if let Some(host) = browser.host() {
        let mut visitor = EntryCollector::new(entries.clone());
        host.navigation_entries(Some(&mut visitor), 0);
    }
    let live = std::mem::take(&mut *entries.lock().expect("entries"));
    if live.is_empty() {
        return;
    }
    let mut st = shared.state();
    let Some(rec) = st.tabs.get_mut(&tab) else {
        return;
    };
    if rec.generation != generation {
        return;
    }
    let current = live
        .iter()
        .position(|(_, _, c)| *c)
        .unwrap_or(live.len() - 1);
    if live.len() > 1 {
        rec.virtual_forward.clear();
    }
    let mut history: Vec<HistoryEntry> = rec.history[..rec.live_offset].to_vec();
    history.extend(
        live.into_iter()
            .map(|(url, title, _)| HistoryEntry { url, title }),
    );
    history.extend(rec.virtual_forward.iter().cloned());
    rec.index = rec.live_offset + current;
    rec.history = history;
}

/// JS that installs `css` in a `<style>` element as early as possible and
/// keeps it there (some pages rebuild `<head>`).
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

fn trace(msg: &str) {
    if std::env::var_os("DSURF_TRACE").is_some() {
        eprintln!("[dsurf-trace] {msg}");
    }
}

fn is_current(shared: &Arc<Shared>, tab: TabId, generation: u64) -> bool {
    shared
        .state()
        .tabs
        .get(&tab)
        .is_some_and(|r| r.generation == generation)
}

wrap_navigation_entry_visitor! {
    struct EntryCollector {
        out: Arc<Mutex<Vec<(String, String, bool)>>>,
    }

    impl NavigationEntryVisitor {
        fn visit(
            &self,
            entry: Option<&mut NavigationEntry>,
            current: i32,
            _index: i32,
            _total: i32,
        ) -> i32 {
            if let Some(entry) = entry {
                let url = CefString::from(&entry.url()).to_string();
                let title = CefString::from(&entry.title()).to_string();
                self.out.lock().expect("entries").push((url, title, current != 0));
            }
            1
        }
    }
}

wrap_client! {
    struct TabClient {
        shared: Arc<Shared>,
        tab: TabId,
        generation: u64,
    }

    impl Client {
        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(TabDisplayHandler::new(self.shared.clone(), self.tab, self.generation))
        }

        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(TabLifeSpanHandler::new(self.shared.clone(), self.tab, self.generation))
        }

        fn request_handler(&self) -> Option<RequestHandler> {
            Some(TabRequestHandler::new(self.shared.clone(), self.tab, self.generation))
        }

        fn load_handler(&self) -> Option<LoadHandler> {
            Some(TabLoadHandler::new(self.shared.clone(), self.tab, self.generation))
        }

        fn download_handler(&self) -> Option<DownloadHandler> {
            self.shared.download_dir.lock().expect("download dir").as_ref()?;
            Some(TabDownloadHandler::new(self.shared.clone(), self.tab))
        }

        fn keyboard_handler(&self) -> Option<KeyboardHandler> {
            let window = self.shared.state().tabs.get(&self.tab).map(|t| t.window)?;
            self.shared.config.accelerators.as_ref()?;
            Some(ShortcutHandler::new(self.shared.clone(), window, false))
        }

        fn drag_handler(&self) -> Option<DragHandler> {
            Some(TabDragHandler::new(self.shared.clone(), self.tab))
        }
    }
}

wrap_drag_handler! {
    struct TabDragHandler {
        shared: Arc<Shared>,
        tab: TabId,
    }

    impl DragHandler {
        fn on_drag_enter(
            &self,
            _browser: Option<&mut Browser>,
            drag_data: Option<&mut DragData>,
            _mask: DragOperationsMask,
        ) -> ::std::os::raw::c_int {
            // A tab dragged from dsurf's sidebar carries "dsurf-tab:<id>":
            // dropping it on a page splits the view instead of navigating.
            let text = drag_data
                .map(|d| CefString::from(&d.fragment_text()).to_string())
                .unwrap_or_default();
            let Some(id) = text.trim().strip_prefix("dsurf-tab:").and_then(|x| x.parse::<u64>().ok()) else {
                return 0;
            };
            if id != self.tab.0 {
                self.shared.emit(EngineEvent::TabDroppedOnPage { onto: self.tab, dragged: TabId(id) });
            }
            1
        }
    }
}

/// Background of the window and UI view (matches the UI's dark theme so
/// resizing never flashes white).
const UI_BACKGROUND: u32 = 0xFF_16_16_1C;
/// Popup target name the Glance hook uses; such popups become previews.
const GLANCE_TARGET: &str = "_dsurf_glance";
/// Alt+click on a link opens it in Glance (a floating preview) instead of
/// downloading it. The page could call this itself; the worst it can do is
/// open a preview, like any popup.
const GLANCE_HOOK: &str = "addEventListener('click', e => { if (!e.altKey || e.button !== 0 || e.defaultPrevented) return; \
const a = e.target.closest && e.target.closest('a[href]'); if (!a || !/^https?:/.test(a.href)) return; \
e.preventDefault(); e.stopImmediatePropagation(); window.open(a.href, '_dsurf_glance'); }, true);";

/// Gap around the page card and between split panes, in DIP.
const CARD_INSET: i32 = 6;

#[cfg(target_os = "windows")]
type OsEvent = sys::MSG;
#[cfg(target_os = "linux")]
type OsEvent = sys::XEvent;
#[cfg(target_os = "macos")]
type OsEvent = sys::NSEvent;

const EVENTFLAG_SHIFT_DOWN: u32 = 1 << 1;
const EVENTFLAG_CONTROL_DOWN: u32 = 1 << 2;
const EVENTFLAG_ALT_DOWN: u32 = 1 << 3;
const EVENTFLAG_COMMAND_DOWN: u32 = 1 << 7;

wrap_keyboard_handler! {
    struct ShortcutHandler {
        shared: Arc<Shared>,
        window: WindowId,
        is_float: bool,
    }

    impl KeyboardHandler {
        fn on_pre_key_event(
            &self,
            _browser: Option<&mut Browser>,
            event: Option<&KeyEvent>,
            _os_event: Option<&mut OsEvent>,
            _is_keyboard_shortcut: Option<&mut i32>,
        ) -> i32 {
            let Some(event) = event else { return 0 };
            // While the floating bar is open, typing belongs to it even if
            // the OS kept focus on the page or sidebar: forward the key.
            if !self.is_float {
                let float = self.shared.state().windows.get(&self.window).and_then(|w| w.float.clone());
                if let Some((view, c)) = float
                    && c.is_visible() != 0
                    && c.bounds().width > 1
                    && let Some(host) = view.browser().and_then(|b| b.host())
                {
                    host.send_key_event(Some(event));
                    return 1;
                }
            }
            if event.type_ != KeyEventType::RAWKEYDOWN {
                return 0;
            }
            let Some(map) = &self.shared.config.accelerators else { return 0 };
            let m = event.modifiers;
            let press = KeyPress {
                key_code: event.windows_key_code,
                ctrl: m & EVENTFLAG_CONTROL_DOWN != 0,
                shift: m & EVENTFLAG_SHIFT_DOWN != 0,
                alt: m & EVENTFLAG_ALT_DOWN != 0,
                meta: m & EVENTFLAG_COMMAND_DOWN != 0,
            };
            match map(press) {
                Some(command) => {
                    self.shared.emit(EngineEvent::Accelerator { window: self.window, command });
                    1
                }
                None => 0,
            }
        }
    }
}

wrap_client! {
    struct UiClient {
        shared: Arc<Shared>,
        window: WindowId,
        // drag: the sidebar sets the window's drag regions; floating views don't.
        drag: bool,
    }

    impl Client {
        fn keyboard_handler(&self) -> Option<KeyboardHandler> {
            self.shared.config.accelerators.as_ref()?;
            Some(ShortcutHandler::new(self.shared.clone(), self.window, !self.drag))
        }

        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(NoPopups::new())
        }

        fn drag_handler(&self) -> Option<DragHandler> {
            self.drag.then(|| UiDragHandler::new(self.shared.clone(), self.window))
        }
    }
}

wrap_drag_handler! {
    struct UiDragHandler {
        shared: Arc<Shared>,
        window: WindowId,
    }

    impl DragHandler {
        fn on_draggable_regions_changed(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            regions: Option<&[DraggableRegion]>,
        ) {
            // The sidebar sits at the window's top-left corner, so its
            // coordinates are window coordinates.
            let native = self.shared.state().windows.get(&self.window).and_then(|w| w.window.clone());
            if let Some(native) = native {
                native.set_draggable_regions(regions);
            }
        }
    }
}

wrap_life_span_handler! {
    struct NoPopups {}

    impl LifeSpanHandler {
        fn on_before_popup(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _popup_id: i32,
            _target_url: Option<&CefString>,
            _target_frame_name: Option<&CefString>,
            _target_disposition: WindowOpenDisposition,
            _user_gesture: i32,
            _popup_features: Option<&PopupFeatures>,
            _window_info: Option<&mut WindowInfo>,
            _client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            _extra_info: Option<&mut Option<DictionaryValue>>,
            _no_javascript_access: Option<&mut i32>,
        ) -> i32 {
            1
        }
    }
}

wrap_browser_view_delegate! {
    struct UiViewDelegate {
        width: Arc<std::sync::atomic::AtomicI32>,
        style: RuntimeStyle,
    }

    impl ViewDelegate {
        fn preferred_size(&self, _view: Option<&mut View>) -> Size {
            Size { width: self.width.load(std::sync::atomic::Ordering::Relaxed), height: 600 }
        }
    }

    impl BrowserViewDelegate {
        fn browser_runtime_style(&self) -> RuntimeStyle {
            self.style
        }
    }
}

wrap_browser_view_delegate! {
    struct BarViewDelegate {
        height: Arc<std::sync::atomic::AtomicI32>,
        style: RuntimeStyle,
    }

    impl ViewDelegate {
        fn preferred_size(&self, _view: Option<&mut View>) -> Size {
            Size { width: 600, height: self.height.load(std::sync::atomic::Ordering::Relaxed) }
        }
    }

    impl BrowserViewDelegate {
        fn browser_runtime_style(&self) -> RuntimeStyle {
            self.style
        }
    }
}

wrap_panel_delegate! {
    struct ContentPanelDelegate {}

    impl ViewDelegate {}

    impl PanelDelegate {}
}

wrap_load_handler! {
    struct TabLoadHandler {
        shared: Arc<Shared>,
        tab: TabId,
        generation: u64,
    }

    impl LoadHandler {
        fn on_load_start(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _transition_type: TransitionType,
        ) {
            let Some(frame) = frame else { return };
            if frame.is_main() == 0 {
                return;
            }

            let Some(filter) = &self.shared.config.request_filter else { return };
            let url = CefString::from(&frame.url()).to_string();

            if let Some(css) = filter.cosmetic_css(&url) {
                frame.execute_java_script(
                    Some(&s(&cosmetic_injector(&css))),
                    Some(&s("dsurf://shields/cosmetic.js")),
                    0,
                );
            }
        }

        fn on_loading_state_change(
            &self,
            _browser: Option<&mut Browser>,
            is_loading: i32,
            _can_go_back: i32,
            _can_go_forward: i32,
        ) {
            trace(&format!("loading {} gen {} = {}", self.tab, self.generation, is_loading));
            if is_current(&self.shared, self.tab, self.generation) {
                self.shared.emit(EngineEvent::LoadingChanged {
                    tab: self.tab,
                    loading: is_loading != 0,
                });
            }
        }

        fn on_load_error(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            error_code: Errorcode,
            error_text: Option<&CefString>,
            failed_url: Option<&CefString>,
        ) {
            trace(&format!(
                "load_error {} gen {} code {:?} {:?} {:?}",
                self.tab,
                self.generation,
                sys::cef_errorcode_t::from(error_code) as i32,
                error_text.map(CefString::to_string),
                failed_url.map(CefString::to_string)
            ));
        }
    }
}

wrap_life_span_handler! {
    struct TabLifeSpanHandler {
        shared: Arc<Shared>,
        tab: TabId,
        generation: u64,
    }

    impl LifeSpanHandler {
        fn on_after_created(&self, browser: Option<&mut Browser>) {
            let Some(browser) = browser.cloned() else { return };
            trace(&format!("after_created {} gen {} current {}", self.tab, self.generation, is_current(&self.shared, self.tab, self.generation)));
            if !is_current(&self.shared, self.tab, self.generation) {
                return;
            }
            let registration = browser.host().and_then(|host| {
                let mut observer = DevToolsObserver::new(self.shared.clone(), self.tab);
                host.add_dev_tools_message_observer(Some(&mut observer))
            });
            let mut st = self.shared.state();
            if let Some(rec) = st.tabs.get_mut(&self.tab)
                && rec.generation == self.generation
            {
                rec.browser = Some(browser);
                rec.devtools_registration = registration;
                // A new browser: its Page domain and new-document scripts
                // start fresh.
                rec.page_enabled = false;
                rec.doc_script = None;
            }
        }

        fn on_before_popup(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _popup_id: i32,
            target_url: Option<&CefString>,
            target_frame_name: Option<&CefString>,
            target_disposition: WindowOpenDisposition,
            _user_gesture: i32,
            _popup_features: Option<&PopupFeatures>,
            _window_info: Option<&mut WindowInfo>,
            _client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            _extra_info: Option<&mut Option<DictionaryValue>>,
            _no_javascript_access: Option<&mut i32>,
        ) -> i32 {
            let glance = target_frame_name.is_some_and(|n| n.to_string() == GLANCE_TARGET);
            trace(&format!("before_popup {} {:?} {:?}", self.tab, target_url.map(CefString::to_string), sys::cef_window_open_disposition_t::from(target_disposition) as i32));
            // Without dsurf's UI, keep CEF's default (a new native window).
            if self.shared.config.ui.is_none() {
                return 0;
            }
            let url = target_url.map(CefString::to_string).unwrap_or_default();
            let name = target_frame_name.map(CefString::to_string).unwrap_or_default();
            if let Some(channel) = name.strip_prefix("_dsurf_").filter(|c| *c != "glance") {
                if is_current(&self.shared, self.tab, self.generation) {
                    self.shared.emit(EngineEvent::PageMessage {
                        tab: self.tab,
                        channel: channel.chars().take(32).collect(),
                        payload: url.chars().take(4096).collect(),
                    });
                }
                return 1;
            }
            if validate_url(&url).is_ok() && is_current(&self.shared, self.tab, self.generation) {
                self.shared.emit(EngineEvent::PopupRequested {
                    tab: self.tab,
                    url,
                    background: target_disposition == WindowOpenDisposition::NEW_BACKGROUND_TAB,
                    glance,
                });
            }
            1
        }

        fn do_close(&self, _browser: Option<&mut Browser>) -> i32 {
            trace(&format!("do_close {} gen {}", self.tab, self.generation));
            0
        }

        fn on_before_close(&self, _browser: Option<&mut Browser>) {
            trace(&format!("before_close {} gen {}", self.tab, self.generation));
            let (spawn, detach) = {
                let mut st = self.shared.state();
                let Some(rec) = st.tabs.get_mut(&self.tab) else { return };
                if rec.generation == self.generation {
                    rec.browser = None;
                    rec.devtools_registration = None;
                }
                let mut detach = None;
                rec.closing.retain_mut(|(g, v)| {
                    if *g == self.generation {
                        detach = v.take();
                        false
                    } else {
                        true
                    }
                });
                let wid = rec.window;
                let spawn = if rec.closing.is_empty() { rec.pending_spawn.take() } else { None };
                let window = st.windows.get(&wid).map(|w| w.content.clone());
                (spawn, detach.zip(window))
            };
            if detach.is_none() && spawn.is_none() {
                return;
            }
            // CEF is mid-teardown here; mutating the view tree now crashes
            // Chromium. Finish on a fresh UI-thread task.
            let mut task = AfterClose::new(
                self.shared.clone(),
                self.tab,
                Arc::new(Mutex::new(detach)),
                Arc::new(Mutex::new(spawn)),
            );
            post_task(ThreadId::UI, Some(&mut task));
        }
    }
}

wrap_task! {
    struct SetDocScript {
        shared: Arc<Shared>,
        tab: TabId,
        generation: u64,
        source: String,
    }

    impl Task {
        fn execute(&self) {
            if is_current(&self.shared, self.tab, self.generation) {
                CefEngine { shared: self.shared.clone() }.set_doc_script(self.tab, &self.source);
            }
        }
    }
}

wrap_task! {
    struct HideOverlay {
        shared: Arc<Shared>,
        window: WindowId,
        controller: OverlayController,
    }

    impl Task {
        fn execute(&self) {
            // Only hide if nobody opened the bar for real meanwhile.
            if self.controller.bounds().width > 1 {
                return;
            }
            self.controller.set_visible(0);
            // Give keyboard focus back to the visible page.
            let view = {
                let st = self.shared.state();
                st.tabs
                    .values()
                    .filter(|t| t.window == self.window && t.lifecycle == Lifecycle::Active && !t.overlay)
                    .find_map(|t| t.view.clone())
            };
            if let Some(v) = view
                && v.is_attached() != 0
            {
                v.request_focus();
            }
        }
    }
}

/// Running sidebar glides: window → (generation, target width).
fn sidebar_anims() -> MutexGuard<'static, HashMap<WindowId, (u64, i32)>> {
    static ANIMS: std::sync::OnceLock<Mutex<HashMap<WindowId, (u64, i32)>>> =
        std::sync::OnceLock::new();
    ANIMS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Sidebar glide length.
const SIDEBAR_GLIDE_MS: f64 = 220.0;

wrap_task! {
    struct SidebarGlide {
        shared: Arc<Shared>,
        window: WindowId,
        from: i32,
        to: i32,
        start: std::time::Instant,
        generation: u64,
    }

    impl Task {
        fn execute(&self) {
            if sidebar_anims().get(&self.window).map(|a| a.0) != Some(self.generation) {
                return;
            }
            let t = (self.start.elapsed().as_secs_f64() * 1000.0 / SIDEBAR_GLIDE_MS).min(1.0);
            // ease-out quint: quick start, soft landing
            let e = 1.0 - (1.0 - t).powi(5);
            let w = self.from + ((f64::from(self.to - self.from)) * e).round() as i32;
            let engine = CefEngine { shared: self.shared.clone() };
            engine.apply_sidebar_width(self.window, if t >= 1.0 { self.to } else { w });
            if t >= 1.0 {
                sidebar_anims().remove(&self.window);
                return;
            }
            let mut next = SidebarGlide::new(
                self.shared.clone(),
                self.window,
                self.from,
                self.to,
                self.start,
                self.generation,
            );
            post_delayed_task(ThreadId::UI, Some(&mut next), 16);
        }
    }
}

wrap_task! {
    struct FocusView {
        view: BrowserView,
    }

    impl Task {
        fn execute(&self) {
            // The window may have closed since the focus was queued.
            if self.view.is_attached() == 0
                || self.view.window().is_none_or(|w| w.is_closed() != 0)
            {
                return;
            }
            self.view.request_focus();
            if let Some(host) = self.view.browser().and_then(|b| b.host()) {
                host.set_focus(1);
            }
        }
    }
}

/// Make a downloaded file name safe: no directories, no control or
/// reserved characters, no Windows device names, bounded length.
pub fn safe_file_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    let mut out: String = base
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    out = out
        .trim_matches(|c: char| c == '.' || c.is_whitespace())
        .to_owned();
    let stem = out.split('.').next().unwrap_or("").to_ascii_uppercase();
    const RESERVED: &[&str] = &[
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "LPT1", "LPT2", "LPT3",
    ];
    if out.is_empty() || RESERVED.contains(&stem.as_str()) {
        out = format!(
            "download{}",
            if out.is_empty() {
                String::new()
            } else {
                format!("-{out}")
            }
        );
    }
    if out.chars().count() > 150 {
        let ext = out
            .rsplit_once('.')
            .map(|(_, e)| e.chars().take(10).collect::<String>());
        let head: String = out.chars().take(130).collect();
        out = match ext {
            Some(e) => format!("{head}.{e}"),
            None => head,
        };
    }
    out
}

/// `dir/name`, or `dir/name (2).ext` etc. if taken.
fn unique_path(dir: &std::path::Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = name.rsplit_once('.').map_or((name, ""), |(s, e)| (s, e));
    for i in 2..1000 {
        let candidate = if ext.is_empty() {
            format!("{stem} ({i})")
        } else {
            format!("{stem} ({i}).{ext}")
        };
        let p = dir.join(candidate);
        if !p.exists() {
            return p;
        }
    }
    first
}

wrap_download_handler! {
    struct TabDownloadHandler {
        shared: Arc<Shared>,
        tab: TabId,
    }

    impl DownloadHandler {
        fn can_download(
            &self,
            _browser: Option<&mut Browser>,
            _url: Option<&CefString>,
            _request_method: Option<&CefString>,
        ) -> i32 {
            1
        }

        fn on_before_download(
            &self,
            _browser: Option<&mut Browser>,
            _download_item: Option<&mut DownloadItem>,
            suggested_name: Option<&CefString>,
            callback: Option<&mut BeforeDownloadCallback>,
        ) -> i32 {
            let dir = self.shared.download_dir.lock().expect("download dir").clone();
            let (Some(dir), Some(callback)) = (dir, callback) else {
                return 0;
            };
            let dir = &dir;
            let name = safe_file_name(&suggested_name.map(CefString::to_string).unwrap_or_default());
            let _ = std::fs::create_dir_all(dir);
            let path = unique_path(dir, &name);
            callback.cont(Some(&s(&path.to_string_lossy())), 0);
            1
        }

        fn on_download_updated(
            &self,
            _browser: Option<&mut Browser>,
            download_item: Option<&mut DownloadItem>,
            callback: Option<&mut DownloadItemCallback>,
        ) {
            let Some(item) = download_item else { return };
            let id = item.id();
            let state = if item.is_complete() != 0 {
                "complete"
            } else if item.is_canceled() != 0 {
                "canceled"
            } else if item.is_interrupted() != 0 {
                "interrupted"
            } else {
                "in_progress"
            };
            {
                let mut d = self.shared.downloads.lock().expect("downloads");
                if state == "in_progress" {
                    if let Some(cb) = callback {
                        d.insert(id, cb.clone());
                    }
                } else {
                    d.remove(&id);
                }
            }
            self.shared.emit(EngineEvent::DownloadUpdated {
                tab: Some(self.tab),
                id,
                url: CefString::from(&item.url()).to_string(),
                path: CefString::from(&item.full_path()).to_string(),
                received: item.received_bytes(),
                total: item.total_bytes(),
                state: state.to_owned(),
            });
        }
    }
}

/// Remove a tab view from whichever panel holds it (the content panel, or
/// a split-grid row).
fn detach_view(view: &BrowserView, fallback: &Panel) {
    let mut as_view = View::from(view);
    let panel = as_view
        .parent_view()
        .and_then(|p| p.as_panel())
        .unwrap_or_else(|| fallback.clone());
    panel.remove_child_view(Some(&mut as_view));
    panel.layout();
}

/// Attempts at creating a browser while its request context initialises
/// (50 ms apart).
const SPAWN_RETRIES: u32 = 100;

wrap_task! {
    struct RetrySpawn {
        shared: Arc<Shared>,
        tab: TabId,
        generation: u64,
        url: String,
        visible: bool,
        attempt: u32,
    }

    impl Task {
        fn execute(&self) {
            // Superseded (tab closed, discarded or respawned meanwhile)?
            if !is_current(&self.shared, self.tab, self.generation) {
                return;
            }
            let engine = CefEngine { shared: self.shared.clone() };
            let visible = self
                .shared
                .state()
                .tabs
                .get(&self.tab)
                .map_or(self.visible, |t| t.lifecycle == Lifecycle::Active);
            if engine.spawn_browser_attempt(self.tab, &self.url, visible, self.attempt).is_err() {
                self.shared.emit(EngineEvent::TabCrashed { tab: self.tab });
            }
        }
    }
}

wrap_task! {
    struct AfterClose {
        shared: Arc<Shared>,
        tab: TabId,
        detach: Arc<Mutex<Option<(BrowserView, Panel)>>>,
        spawn: Arc<Mutex<Option<(String, bool)>>>,
    }

    impl Task {
        fn execute(&self) {
            if let Some((view, window)) = self.detach.lock().expect("detach").take() {
                detach_view(&view, &window);
            }
            if let Some((url, visible)) = self.spawn.lock().expect("spawn").take() {
                trace(&format!("deferred spawn {} {url}", self.tab));
                let engine = CefEngine { shared: self.shared.clone() };
                if engine.spawn_browser(self.tab, &url, visible).is_err() {
                    self.shared.emit(EngineEvent::TabCrashed { tab: self.tab });
                }
            }
        }
    }
}

wrap_display_handler! {
    struct TabDisplayHandler {
        shared: Arc<Shared>,
        tab: TabId,
        generation: u64,
    }

    impl DisplayHandler {
        fn on_address_change(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            url: Option<&CefString>,
        ) {
            let (Some(browser), Some(frame)) = (browser, frame) else { return };
            trace(&format!("address_change {} gen {} main {} url {:?}", self.tab, self.generation, frame.is_main(), url.map(CefString::to_string)));
            if frame.is_main() == 0 || !is_current(&self.shared, self.tab, self.generation) {
                return;
            }
            sync_history(&self.shared, self.tab, self.generation, browser);
            let url = url.map(CefString::to_string).unwrap_or_default();
            self.shared.emit(EngineEvent::NavigationCommitted { tab: self.tab, url });
        }

        fn on_favicon_urlchange(&self, _browser: Option<&mut Browser>, icon_urls: Option<&mut CefStringList>) {
            if !is_current(&self.shared, self.tab, self.generation) {
                return;
            }
            let url = icon_urls.and_then(|l| l.clone().into_iter().next()).unwrap_or_default();
            self.shared.emit(EngineEvent::FaviconChanged { tab: self.tab, url });
        }

        fn on_title_change(&self, browser: Option<&mut Browser>, title: Option<&CefString>) {
            if !is_current(&self.shared, self.tab, self.generation) {
                return;
            }
            let title = title.map(CefString::to_string).unwrap_or_default();
            {
                let mut st = self.shared.state();
                if let Some(rec) = st.tabs.get_mut(&self.tab) {
                    let i = rec.index;
                    if let Some(entry) = rec.history.get_mut(i) {
                        entry.title = title.clone();
                    }
                }
            }
            let mut browser = browser.cloned();
            // With dsurf's own UI the shell titles the window after the
            // active tab; otherwise follow this tab.
            if self.shared.config.ui.is_none()
                && let Some(window) =
                browser_view_get_for_browser(browser.as_mut()).and_then(|v| v.window())
            {
                let label = if title.is_empty() {
                    dsurf_branding::PRODUCT_NAME.to_owned()
                } else {
                    format!("{title} - {}", dsurf_branding::PRODUCT_NAME)
                };
                window.set_title(Some(&s(&label)));
            }
            self.shared.emit(EngineEvent::TitleChanged { tab: self.tab, title });
        }
    }
}

wrap_request_handler! {
    struct TabRequestHandler {
        shared: Arc<Shared>,
        tab: TabId,
        generation: u64,
    }

        impl RequestHandler {
        fn on_before_browse(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _user_gesture: i32,
            _is_redirect: i32,
        ) -> i32 {
            let (Some(frame), Some(request)) = (frame, request) else { return 0 };
            if frame.is_main() == 0 || !is_current(&self.shared, self.tab, self.generation) {
                return 0;
            }
            // Scriptlets and dsurf's page hooks must run before the page's
            // own scripts: register them for the document about to load.
            let url = CefString::from(&request.url()).to_string();
            let mut source = String::new();
            if let Some(hook) = &self.shared.config.page_hook {
                source.push_str(&hook(&url));
                source.push('\n');
            } else if self.shared.config.ui.is_some() {
                source.push_str(GLANCE_HOOK);
                source.push('\n');
            }
            if let Some(filter) = &self.shared.config.request_filter
                && let Some(script) = filter.page_script(&url)
            {
                source.push_str(&script);
            }
                        // Never call into DevTools from inside this navigation callback
            // (re-entrancy crashes Chromium); do it on the next task.
            let mut task = SetDocScript::new(self.shared.clone(), self.tab, self.generation, source);
            post_task(ThreadId::UI, Some(&mut task));
            0
        }

        fn resource_request_handler(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _request: Option<&mut Request>,
            _is_navigation: i32,
            _is_download: i32,
            _request_initiator: Option<&CefString>,
            _disable_default_handling: Option<&mut i32>,
        ) -> Option<ResourceRequestHandler> {
            let lite = self
                .shared
                .state()
                .tabs
                .get(&self.tab)
                .is_some_and(|r| r.lite_mode);
            if self.shared.config.request_filter.is_none() && !lite {
                return None;
            }
            Some(TabResourceHandler::new(self.shared.clone(), self.tab, lite))
        }

        fn on_render_process_terminated(
            &self,
            _browser: Option<&mut Browser>,
            _status: TerminationStatus,
            _error_code: i32,
            _error_string: Option<&CefString>,
        ) {
            if is_current(&self.shared, self.tab, self.generation) {
                self.shared.emit(EngineEvent::TabCrashed { tab: self.tab });
            }
        }
    }
}

fn resource_kind(t: ResourceType) -> ResourceKind {
    match t {
        ResourceType::MAIN_FRAME | ResourceType::NAVIGATION_PRELOAD_MAIN_FRAME => {
            ResourceKind::Document
        }
        ResourceType::SUB_FRAME | ResourceType::NAVIGATION_PRELOAD_SUB_FRAME => {
            ResourceKind::Subdocument
        }
        ResourceType::STYLESHEET => ResourceKind::Stylesheet,
        ResourceType::SCRIPT | ResourceType::WORKER | ResourceType::SHARED_WORKER => {
            ResourceKind::Script
        }
        ResourceType::IMAGE | ResourceType::FAVICON => ResourceKind::Image,
        ResourceType::FONT_RESOURCE => ResourceKind::Font,
        ResourceType::MEDIA => ResourceKind::Media,
        ResourceType::XHR => ResourceKind::Xhr,
        ResourceType::PING | ResourceType::CSP_REPORT => ResourceKind::Ping,
        ResourceType::OBJECT | ResourceType::PLUGIN_RESOURCE => ResourceKind::Object,
        _ => ResourceKind::Other,
    }
}

// Runs on Chromium's IO thread: touch only the filter and the state mutex,
// never UI-thread CEF objects.
wrap_resource_request_handler! {
    struct TabResourceHandler {
        shared: Arc<Shared>,
        tab: TabId,
        lite_mode: bool,
    }

    impl ResourceRequestHandler {
        fn on_before_resource_load(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _callback: Option<&mut Callback>,
        ) -> ReturnValue {
            let Some(request) = request else { return ReturnValue::CONTINUE };
            let url = CefString::from(&request.url()).to_string();
            let kind = resource_kind(request.resource_type());
            if kind == ResourceKind::Document
                && let Some(filter) = &self.shared.config.request_filter
                && let Some(clean) = filter.rewrite_navigation(&url)
                && validate_url(&clean).is_ok()
            {
                // Changing the URL here makes Chromium redirect internally.
                trace(&format!("rewrite {} {url} -> {clean}", self.tab));
                request.set_url(Some(&s(&clean)));
                return ReturnValue::CONTINUE;
            }
            let lite_block = self.lite_mode
                && matches!(kind, ResourceKind::Image | ResourceKind::Media | ResourceKind::Font);
            let filter_block = !lite_block
                && self.shared.config.request_filter.as_ref().is_some_and(|f| {
                    let first_party = if kind == ResourceKind::Document {
                        url.clone()
                    } else {
                        browser
                            .and_then(|b| b.main_frame())
                            .map(|f| CefString::from(&f.url()).to_string())
                            .filter(|u| !u.is_empty())
                            .unwrap_or_else(|| CefString::from(&request.referrer_url()).to_string())
                    };
                    f.check(&url, &first_party, kind) == FilterDecision::Block
                });
            if lite_block || filter_block {
                if filter_block
                    && let Some(rec) = self.shared.state().tabs.get_mut(&self.tab)
                {
                    rec.blocked_requests += 1;
                }
                trace(&format!("blocked {} {kind:?} {url}", self.tab));
                return ReturnValue::CANCEL;
            }
            ReturnValue::CONTINUE
        }
    }
}

wrap_dev_tools_message_observer! {
    struct DevToolsObserver {
        shared: Arc<Shared>,
        tab: TabId,
    }

    impl DevToolsMessageObserver {
        /// Raw protocol message. Replies carry `id`; events carry `method`
        /// (ignored until the agent subscribes to events in Phase 4).
        fn on_dev_tools_message(&self, _browser: Option<&mut Browser>, message: Option<&[u8]>) -> i32 {
            let Some(bytes) = message else { return 0 };
            let Ok(value) = serde_json::from_slice::<Value>(bytes) else { return 0 };
                        let Some(id) = value.get("id").and_then(Value::as_i64) else {
                if self.shared.state().devtools_event_tabs.contains(&self.tab)
                    && let Some(method) = value.get("method").and_then(Value::as_str)
                {
                    let params = value.get("params").cloned().unwrap_or(Value::Null);
                    self.shared.emit(EngineEvent::DevToolsEvent { tab: self.tab, method: method.to_owned(), params });
                }
                return 1;
            };
                        let Ok(id) = i32::try_from(id) else { return 1 };
            let doc = self.shared.state().doc_script_msgs.remove(&id);
                        if let Some(tab) = doc {
                trace(&format!("doc script for {tab}: {}", value.to_string().chars().take(200).collect::<String>()));
                if let Some(ident) = value["result"]["identifier"].as_str()
                    && let Some(t) = self.shared.state().tabs.get_mut(&tab)
                {
                    t.doc_script = Some(ident.to_owned());
                }
                return 1;
            }
            let pending = self.shared.state().pending_calls.remove(&id);
            let Some((tab, call)) = pending else { return 1 };
            let result = match (value.get("result"), value.get("error")) {
                (_, Some(error)) => Err(error
                    .get("message")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| error.to_string())),
                (Some(result), None) => Ok(result.clone()),
                (None, None) => Ok(Value::Null),
            };
            debug_assert_eq!(tab, self.tab);
            self.shared.emit(EngineEvent::DevToolsResult { call, tab, result });
            1
        }
    }
}

wrap_browser_view_delegate! {
    struct TabViewDelegate {
        toolbar: ChromeToolbarType,
        style: RuntimeStyle,
    }

    impl ViewDelegate {}

    impl BrowserViewDelegate {
        fn chrome_toolbar_type(&self, _browser_view: Option<&mut BrowserView>) -> ChromeToolbarType {
            self.toolbar
        }

        fn browser_runtime_style(&self) -> RuntimeStyle {
            self.style
        }
    }
}

wrap_window_delegate! {
    struct DsurfWindowDelegate {
        shared: Arc<Shared>,
        window: WindowId,
    }

    impl ViewDelegate {
        fn preferred_size(&self, _view: Option<&mut View>) -> Size {
            Size { width: 1280, height: 800 }
        }
    }

    impl PanelDelegate {}

    impl WindowDelegate {
        fn on_window_created(&self, window: Option<&mut Window>) {
            let Some(window) = window.cloned() else { return };
            let parts = {
                let mut st = self.shared.state();
                st.windows.get_mut(&self.window).map(|rec| {
                    rec.window = Some(window.clone());
                    (rec.column.clone(), rec.ui_view.clone())
                })
            };
            let Some((content, ui_view)) = parts else { return };
            window.set_title(Some(&s(dsurf_branding::PRODUCT_NAME)));
            let mut content_view = View::from(&content);
            match ui_view {
                Some(ui_view) => {
                    let settings = BoxLayoutSettings {
                        horizontal: 1,
                        cross_axis_alignment: AxisAlignment::STRETCH,
                        ..Default::default()
                    };
                    let layout = window.set_to_box_layout(Some(&settings));
                    let mut as_view = View::from(&ui_view);
                    window.add_child_view(Some(&mut as_view));
                    window.add_child_view(Some(&mut content_view));
                    if let Some(layout) = layout {
                        layout.set_flex_for_view(Some(&mut content_view), 1);
                    }
                    window.set_background_color(UI_BACKGROUND);
                }
                None => {
                    window.set_to_fill_layout();
                    window.add_child_view(Some(&mut content_view));
                }
            }
            window.layout();
            set_app_icon(&window);
            if self.shared.hidden_windows.lock().expect("hidden").contains(&self.window) {
                // Started hidden (agent window): shown on demand.
            } else {
                window.show();
            }
        }

        fn on_window_destroyed(&self, _window: Option<&mut Window>) {
            // Closed by the user (close_window removes the record first).
            let removed = self.shared.state().windows.remove(&self.window);
            let mut events = Vec::new();
            if let Some(rec) = removed {
                let mut st = self.shared.state();
                for tab in rec.tabs {
                    if st.tabs.remove(&tab).is_some() {
                        events.push(EngineEvent::TabClosed { tab });
                    }
                }
                events.push(EngineEvent::WindowClosed { window: self.window });
            }
            // Hidden windows (the background agent's) do not keep dsurf open.
            let last = {
                let hidden = self.shared.hidden_windows.lock().expect("hidden");
                self.shared.state().windows.keys().all(|w| hidden.contains(w))
            };
            self.shared.emit_all(events);
            if last && self.shared.config.quit_when_last_window_closes {
                quit_message_loop();
            }
        }

        fn can_close(&self, _window: Option<&mut Window>) -> i32 {
            1
        }

        fn is_frameless(&self, _window: Option<&mut Window>) -> i32 {
            // dsurf's sidebar provides the drag area and window buttons.
            i32::from(self.shared.config.ui.is_some())
        }

        fn can_resize(&self, _window: Option<&mut Window>) -> i32 {
            1
        }

        fn can_maximize(&self, _window: Option<&mut Window>) -> i32 {
            1
        }

        fn can_minimize(&self, _window: Option<&mut Window>) -> i32 {
            1
        }

        fn window_runtime_style(&self) -> RuntimeStyle {
            self.shared.config.style.runtime()
        }
    }
}

/// dsurf's icon for the window and taskbar (instead of Chromium's).
fn set_app_icon(window: &Window) {
    let Some(mut image) = image_create() else {
        return;
    };
    image.add_png(1.0, Some(dsurf_branding::ICON_PNG_32));
    image.add_png(2.0, Some(dsurf_branding::ICON_PNG_64));
    window.set_window_icon(Some(&mut image));
    let Some(mut big) = image_create() else {
        return;
    };
    big.add_png(1.0, Some(dsurf_branding::ICON_PNG_256));
    window.set_window_app_icon(Some(&mut big));
}
