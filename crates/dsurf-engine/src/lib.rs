//! Engine abstraction for dsurf.
//!
//! This trait is the **only** boundary between dsurf and the web view. The
//! UI, tab manager, agent and Shields talk to [`Engine`]; they never touch
//! WebView2 or WebKitGTK directly. A new backend implements this trait and
//! must pass [`conformance`].
//!
//! Backends:
//! - `dsurf-engine-mock`: in-memory, deterministic; used by tests and UI work.
//! - `dsurf-engine-tauri`: the system web view through Tauri (WebView2 on
//!   Windows, WebKitGTK on Linux).
//!
//! The design follows a narrow-call + event-sink shape: calls return quickly
//! with an id or an error; anything asynchronous (navigation commits,
//! DevTools replies, crashes) arrives as an [`EngineEvent`].

#![forbid(unsafe_code)]

pub mod conformance;
mod filter;
mod types;

pub use filter::*;
pub use types::*;

/// Result alias for engine calls.
pub type Result<T> = std::result::Result<T, EngineError>;

/// Callback that receives engine events. Backends may call it from their UI
/// thread; implementations must not block.
pub type EventSink = Box<dyn FnMut(EngineEvent) + Send>;

/// A browser engine backend.
///
/// The trait is object-safe so the app can hold a `Box<dyn Engine>` chosen at
/// runtime (mock vs web view).
pub trait Engine {
    /// Static facts about this backend. Used by fork-trigger checks
    /// (sandbox, discard fidelity) and by the conformance suite to decide
    /// which checks apply.
    fn capabilities(&self) -> Capabilities;

    /// Install the event sink. Replaces any previous sink.
    fn set_event_sink(&mut self, sink: EventSink);

    /// Load (or lazily create) a profile. Loading an already-loaded profile
    /// with the same spec returns the existing id.
    fn load_profile(&mut self, spec: &ProfileSpec) -> Result<ProfileId>;

    /// Unload a profile to free memory. Fails with
    /// [`EngineError::ProfileInUse`] while it still has open windows.
    fn unload_profile(&mut self, profile: ProfileId) -> Result<()>;

    /// Open a top-level window in a loaded profile.
    fn open_window(&mut self, profile: ProfileId) -> Result<WindowId>;

    /// Close a window and every tab in it.
    fn close_window(&mut self, window: WindowId) -> Result<()>;

    /// Open a tab in a window and start loading `url`.
    fn open_tab(&mut self, window: WindowId, url: &str, opts: TabOptions) -> Result<TabId>;

    /// Recreate a tab from saved history **without loading it**: the tab
    /// starts [`Lifecycle::Discarded`] (no renderer, ~0 RAM) and loads
    /// `history[index]` when activated. Used by session restore.
    fn restore_tab(
        &mut self,
        window: WindowId,
        history: Vec<HistoryEntry>,
        index: usize,
        opts: TabOptions,
    ) -> Result<TabId>;

    /// Close a tab.
    fn close_tab(&mut self, tab: TabId) -> Result<()>;

    /// Navigate a tab. Clears forward history, like a browser does.
    /// A discarded tab is restored first.
    fn navigate(&mut self, tab: TabId, url: &str) -> Result<()>;

    /// Go back one history entry. Returns `false` if there is nothing to go
    /// back to.
    fn go_back(&mut self, tab: TabId) -> Result<bool>;

    /// Go forward one history entry. Returns `false` at the end of history.
    fn go_forward(&mut self, tab: TabId) -> Result<bool>;

    /// Move a tab between lifecycle states (active, hidden, frozen,
    /// discarded). Setting a discarded tab to `Active` restores it.
    fn set_lifecycle(&mut self, tab: TabId, target: Lifecycle) -> Result<()>;

    /// Snapshot of a tab's browser-side state. Works for discarded tabs too;
    /// this is what session restore and the discard emulation rely on.
    fn tab_state(&self, tab: TabId) -> Result<TabState>;

    /// Send a DevTools protocol command to a tab over the engine's
    /// **in-process** channel (never a remote-debugging port). The reply
    /// arrives as [`EngineEvent::DevToolsResult`] with the returned id.
    fn devtools_call(
        &mut self,
        tab: TabId,
        method: &str,
        params: serde_json::Value,
    ) -> Result<CallId>;

    /// Forward this tab's DevTools *events* as [`EngineEvent::DevToolsEvent`]
    /// (off by default; events are only produced for enabled domains).
    fn devtools_events(&mut self, _tab: TabId, _on: bool) {}

    /// Chrome extensions in `tab`'s profile, where the engine supports them
    /// (WebView2). `op` is `{"op":"list"}`, `{"op":"add","path":dir}` (an
    /// unpacked extension folder), `{"op":"enable","id","on"}` or
    /// `{"op":"remove","id"}`. The reply arrives as
    /// [`EngineEvent::DevToolsResult`] with the returned id.
    fn extensions(&mut self, _tab: TabId, _op: serde_json::Value) -> Result<CallId> {
        Err(EngineError::Unsupported("extensions"))
    }
}

/// Validate a saved history before restoring it.
pub fn validate_history(history: &[HistoryEntry], index: usize) -> Result<()> {
    if history.is_empty() || index >= history.len() {
        return Err(EngineError::Backend(format!(
            "invalid history: {} entries, index {index}",
            history.len()
        )));
    }
    history.iter().try_for_each(|e| validate_url(&e.url))
}

/// Minimal URL check shared by backends so they reject the same inputs.
///
/// Accepts `about:` URLs and anything with an explicit `scheme://`. dsurf
/// never turns a malformed URL into a search or agent prompt at this layer;
/// that decision belongs to the omnibox, which must not fall back to a prompt.
pub fn validate_url(url: &str) -> Result<()> {
    let ok = url.starts_with("about:")
        || url.split_once("://").is_some_and(|(scheme, rest)| {
            !scheme.is_empty()
                && !rest.is_empty()
                && scheme
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        });
    if ok {
        Ok(())
    } else {
        Err(EngineError::InvalidUrl(url.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_validation() {
        for good in [
            "https://example.com",
            "about:blank",
            "dsurf://sidebar",
            "file:///tmp/x",
        ] {
            assert!(validate_url(good).is_ok(), "{good}");
        }
        for bad in [
            "",
            "example.com",
            "://x",
            "https://",
            "ht tp://x",
            "javascript:alert(1)",
        ] {
            assert!(validate_url(bad).is_err(), "{bad}");
        }
    }
}
