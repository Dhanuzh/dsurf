use serde::{Deserialize, Serialize};

macro_rules! id_type {
    ($(#[$m:meta])* $name:ident) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub u64);

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "{}#{}", stringify!($name), self.0)
            }
        }
    };
}

id_type!(
    /// A loaded profile (cookie jar, storage, settings).
    ProfileId
);
id_type!(
    /// A top-level browser window.
    WindowId
);
id_type!(
    /// A tab. Stays valid while the tab is discarded.
    TabId
);
id_type!(
    /// A pending DevTools call.
    CallId
);

/// Who a profile is for. The agent profile is isolated from the user's
/// logged-in profile by default (see PLAN.md §6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfilePurpose {
    User,
    Agent,
}

/// Profile storage.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum ProfileStorage {
    /// Persisted under the dsurf user-data directory in `dir_name`.
    Persistent { dir_name: String },
    /// In-memory only; discarded on unload.
    Ephemeral,
}

/// What to load.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ProfileSpec {
    pub name: String,
    pub purpose: ProfilePurpose,
    pub storage: ProfileStorage,
}

impl ProfileSpec {
    /// The default user profile.
    pub fn user_default() -> Self {
        Self {
            name: "Default".into(),
            purpose: ProfilePurpose::User,
            storage: ProfileStorage::Persistent {
                dir_name: "Default".into(),
            },
        }
    }

    /// The isolated agent profile.
    pub fn agent() -> Self {
        Self {
            name: "Agent".into(),
            purpose: ProfilePurpose::Agent,
            storage: ProfileStorage::Persistent {
                dir_name: "Agent".into(),
            },
        }
    }
}

/// Options for a new tab.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabOptions {
    /// Open without focusing.
    pub background: bool,
    /// Agent lite mode: block images, media and fonts to save RAM.
    pub lite_mode: bool,
    /// Show the tab floating above the window's tabs (Glance-style link
    /// preview) instead of in the tab area.
    #[serde(default)]
    pub overlay: bool,
    /// Open in this profile (cookie jar) instead of the window's, e.g. a
    /// workspace bound to a profile. Must be loaded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<ProfileId>,
    /// A dsurf page (settings, library…) shown as a tab: it runs in the UI's
    /// own context and cannot navigate away from dsurf's pages.
    #[serde(default)]
    pub ui: bool,
    /// A page's popup window (sign-in): the view is handed to the opener
    /// as its `window.open` result (see `PopupWindowRequested`) instead of
    /// loading the URL itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub popup: Option<u64>,
}

/// Tab lifecycle, mirroring the Page Lifecycle API plus a visibility state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lifecycle {
    /// Visible and running.
    Active,
    /// Running but not visible.
    Hidden,
    /// Renderer alive, JS and timers stopped.
    Frozen,
    /// Renderer destroyed; only browser-side state remains.
    Discarded,
}

/// One entry in a tab's back/forward history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub url: String,
    pub title: String,
}

/// Browser-side state of a tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabState {
    pub tab: TabId,
    pub window: WindowId,
    pub profile: ProfileId,
    pub history: Vec<HistoryEntry>,
    /// Index of the current entry in `history`.
    pub history_index: usize,
    pub lifecycle: Lifecycle,
    pub lite_mode: bool,
    /// Requests blocked by the request filter (Shields) in this tab.
    pub blocked_requests: u64,
}

impl TabState {
    /// The entry currently shown.
    pub fn current(&self) -> &HistoryEntry {
        &self.history[self.history_index]
    }
}

/// Renderer sandbox status. A public build requires `Enabled`
/// (PLAN.md fork trigger #1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SandboxStatus {
    Enabled,
    Disabled,
    /// Backend has no renderer processes (mock).
    NotApplicable,
}

/// Static facts about a backend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Capabilities {
    /// Backend name, e.g. `"mock"` or `"cef"`.
    pub backend: String,
    /// Chromium version string, if any.
    pub chromium_version: Option<String>,
    pub renderer_sandbox: SandboxStatus,
    /// Backend can discard a tab natively (Chrome's tab discarding).
    pub native_discard: bool,
    /// Discarding and restoring keeps back/forward history
    /// (PLAN.md fork trigger #2).
    pub discard_preserves_history: bool,
}

/// Asynchronous notifications from the engine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type")]
pub enum EngineEvent {
    ProfileLoaded {
        profile: ProfileId,
    },
    ProfileUnloaded {
        profile: ProfileId,
    },
    WindowOpened {
        window: WindowId,
        profile: ProfileId,
    },
    WindowClosed {
        window: WindowId,
    },
    /// The user is moving the window (not sizing it).
    WindowDragged {
        window: WindowId,
    },
    TabOpened {
        tab: TabId,
        window: WindowId,
    },
    TabClosed {
        tab: TabId,
    },
    NavigationCommitted {
        tab: TabId,
        url: String,
    },
    /// The shell's navigation guard held a load back; the tab still shows
    /// what it showed before (nothing, if this was its first page).
    NavigationHeld {
        tab: TabId,
        url: String,
        reason: String,
    },
    TitleChanged {
        tab: TabId,
        title: String,
    },
    LifecycleChanged {
        tab: TabId,
        lifecycle: Lifecycle,
    },
    /// Page load started (`true`) or finished (`false`).
    LoadingChanged {
        tab: TabId,
        loading: bool,
    },
    FaviconChanged {
        tab: TabId,
        url: String,
    },
    /// The page's icon as the engine drew it (PNG), after `FaviconChanged`.
    FaviconImage {
        tab: TabId,
        url: String,
        png: Vec<u8>,
    },
    /// The page asked for a new tab or window (`target=_blank`,
    /// `window.open`, middle click). The engine never opens popups itself;
    /// the shell decides.
    /// A sidebar tab was dragged onto the page of `onto` (split view).
    TabDroppedOnPage {
        onto: TabId,
        dragged: TabId,
    },
    PopupRequested {
        tab: TabId,
        url: String,
        /// Open without focusing (middle click, Ctrl+click).
        background: bool,
        /// Requested as a floating preview (Alt+click).
        glance: bool,
    },
    /// A page started downloading a Chrome extension package (the Chrome
    /// Web Store's "Add to Chrome"). The download itself was cancelled;
    /// the browser may install the extension instead.
    ExtensionOffered {
        tab: TabId,
        url: String,
    },
    /// A program file (.exe, .msi…) is about to be saved: the browser must
    /// answer with `answer_download_check(id, keep)`.
    DownloadCheck {
        tab: TabId,
        id: u64,
        /// Where it will be saved.
        path: String,
        /// The page that started it.
        origin: String,
    },
    /// A page's right-click menu, for the browser to draw (glass). `items`
    /// is JSON: `[{label, cmd, kind, enabled, checked, keys, children}]`.
    /// Answer with `context_menu_answer(id, picked command or None)`.
    ContextMenu {
        tab: TabId,
        id: u64,
        items: String,
        /// Where it was asked for, in the page view's pixels.
        x: i32,
        y: i32,
    },
    /// The permissions sites were given in `tab`'s profile, as JSON:
    /// `[{origin, kind, state}]` (answer to `site_permissions`).
    SitePermissions {
        tab: TabId,
        list: String,
    },
    /// Files from another app were dropped on the sidebar.
    FilesDropped {
        window: WindowId,
        paths: Vec<String>,
    },
    /// Download progress. `tab` is the tab that started it, if known.
    DownloadUpdated {
        tab: Option<TabId>,
        id: u32,
        url: String,
        path: String,
        received: i64,
        total: i64,
        /// `in_progress`, `complete`, `canceled` or `interrupted`.
        state: String,
    },
    /// A dsurf in-page helper (e.g. the element zapper) reported something.
    /// `payload` comes from the page: treat it as untrusted.
    PageMessage {
        tab: TabId,
        channel: String,
        payload: String,
    },
    /// A browser keyboard shortcut was pressed in a window. `command` is the
    /// shell's own name for it (see the backend's accelerator table).
    Accelerator {
        window: WindowId,
        command: String,
    },
    /// A page asked for a popup window (`window.open` with a size, or a
    /// blank window it fills in: sign-in and payment flows). The shell opens
    /// a window with a tab made with `TabOptions::popup = Some(popup)`, in
    /// the opener's profile; if none comes within a few seconds the engine
    /// shows WebView2's own popup window instead.
    PopupWindowRequested {
        tab: TabId,
        popup: u64,
        url: String,
        /// Requested inner size (CSS pixels).
        size: Option<(u32, u32)>,
    },
    /// The page called `window.close()` (only pages opened by a script may).
    CloseRequested {
        tab: TabId,
    },
    /// Renderer crashed; the tab keeps its state and can be reloaded.
    TabCrashed {
        tab: TabId,
        /// "exited", "unresponsive" or "browser" (all of WebView2 went).
        reason: String,
    },
    DevToolsResult {
        call: CallId,
        tab: TabId,
        result: std::result::Result<serde_json::Value, String>,
    },
    /// A DevTools event from a tab with events switched on.
    DevToolsEvent {
        tab: TabId,
        method: String,
        params: serde_json::Value,
    },
}

/// Engine call errors.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EngineError {
    #[error("unknown profile {0}")]
    UnknownProfile(ProfileId),
    #[error("unknown window {0}")]
    UnknownWindow(WindowId),
    #[error("unknown tab {0}")]
    UnknownTab(TabId),
    #[error("profile {0} still has open windows")]
    ProfileInUse(ProfileId),
    #[error("tab {0} is discarded; restore it first")]
    TabDiscarded(TabId),
    #[error("invalid URL: {0:?}")]
    InvalidUrl(String),
    #[error("not supported by this backend: {0}")]
    Unsupported(&'static str),
    #[error("backend error: {0}")]
    Backend(String),
}
