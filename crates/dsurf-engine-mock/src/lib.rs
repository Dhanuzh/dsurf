//! In-memory [`Engine`] backend.
//!
//! Deterministic and synchronous: every call completes immediately and emits
//! its events before returning. Used for unit tests, UI development without
//! Chromium, and as the reference implementation of the conformance suite.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, HashMap};

use dsurf_engine::{
    CallId, Capabilities, Engine, EngineError, EngineEvent, EventSink, HistoryEntry, Lifecycle,
    ProfileId, ProfileSpec, Result, SandboxStatus, TabId, TabOptions, TabState, WindowId,
    validate_history, validate_url,
};
use serde_json::{Value, json};

/// Mock engine. See the crate docs.
#[derive(Default)]
pub struct MockEngine {
    sink: Option<EventSink>,
    next_id: u64,
    profiles: HashMap<ProfileId, ProfileSpec>,
    // BTreeMap keeps window/tab iteration order deterministic.
    windows: BTreeMap<WindowId, Window>,
    tabs: BTreeMap<TabId, TabState>,
}

#[derive(Debug)]
struct Window {
    profile: ProfileId,
    tabs: Vec<TabId>,
}

impl std::fmt::Debug for MockEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MockEngine")
            .field("profiles", &self.profiles.len())
            .field("windows", &self.windows.len())
            .field("tabs", &self.tabs.len())
            .finish_non_exhaustive()
    }
}

impl MockEngine {
    pub fn new() -> Self {
        Self::default()
    }

    fn id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    fn emit(&mut self, event: EngineEvent) {
        if let Some(sink) = self.sink.as_mut() {
            sink(event);
        }
    }

    fn title_for(url: &str) -> String {
        if url == "about:blank" {
            "New Tab".into()
        } else {
            url.to_owned()
        }
    }

    fn tab_mut(&mut self, tab: TabId) -> Result<&mut TabState> {
        self.tabs.get_mut(&tab).ok_or(EngineError::UnknownTab(tab))
    }

    /// Emit commit + title for the tab's current entry.
    fn commit_current(&mut self, tab: TabId) -> Result<()> {
        let entry = self.tab_mut(tab)?.current().clone();
        self.emit(EngineEvent::NavigationCommitted {
            tab,
            url: entry.url,
        });
        self.emit(EngineEvent::TitleChanged {
            tab,
            title: entry.title,
        });
        Ok(())
    }

    /// Bring a discarded tab back. History is kept in full, so the mock
    /// reports `discard_preserves_history = true`.
    fn ensure_live(&mut self, tab: TabId) -> Result<()> {
        let state = self.tab_mut(tab)?;
        if state.lifecycle == Lifecycle::Discarded {
            state.lifecycle = Lifecycle::Active;
            self.emit(EngineEvent::LifecycleChanged {
                tab,
                lifecycle: Lifecycle::Active,
            });
            self.commit_current(tab)?;
        }
        Ok(())
    }

    fn remove_tab(&mut self, tab: TabId) {
        if self.tabs.remove(&tab).is_some() {
            self.emit(EngineEvent::TabClosed { tab });
        }
    }

    fn devtools_reply(&self, tab: TabId, method: &str) -> std::result::Result<Value, String> {
        let state = &self.tabs[&tab];
        match method {
            "Browser.getVersion" => Ok(json!({
                "protocolVersion": "1.3",
                "product": "dsurf-mock/0",
                "userAgent": "dsurf-mock",
            })),
            "Page.getNavigationHistory" => Ok(json!({
                "currentIndex": state.history_index,
                "entries": state.history.iter().enumerate().map(|(i, e)| json!({
                    "id": i, "url": e.url, "title": e.title,
                })).collect::<Vec<_>>(),
            })),
            other => Err(format!("'{other}' wasn't found")),
        }
    }
}

impl Engine for MockEngine {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            backend: "mock".into(),
            chromium_version: None,
            renderer_sandbox: SandboxStatus::NotApplicable,
            native_discard: true,
            discard_preserves_history: true,
        }
    }

    fn set_event_sink(&mut self, sink: EventSink) {
        self.sink = Some(sink);
    }

    fn load_profile(&mut self, spec: &ProfileSpec) -> Result<ProfileId> {
        if let Some((id, _)) = self.profiles.iter().find(|(_, s)| *s == spec) {
            return Ok(*id);
        }
        let id = ProfileId(self.id());
        self.profiles.insert(id, spec.clone());
        self.emit(EngineEvent::ProfileLoaded { profile: id });
        Ok(id)
    }

    fn unload_profile(&mut self, profile: ProfileId) -> Result<()> {
        if !self.profiles.contains_key(&profile) {
            return Err(EngineError::UnknownProfile(profile));
        }
        if self.windows.values().any(|w| w.profile == profile) {
            return Err(EngineError::ProfileInUse(profile));
        }
        self.profiles.remove(&profile);
        self.emit(EngineEvent::ProfileUnloaded { profile });
        Ok(())
    }

    fn open_window(&mut self, profile: ProfileId) -> Result<WindowId> {
        if !self.profiles.contains_key(&profile) {
            return Err(EngineError::UnknownProfile(profile));
        }
        let window = WindowId(self.id());
        self.windows.insert(
            window,
            Window {
                profile,
                tabs: Vec::new(),
            },
        );
        self.emit(EngineEvent::WindowOpened { window, profile });
        Ok(window)
    }

    fn close_window(&mut self, window: WindowId) -> Result<()> {
        let w = self
            .windows
            .remove(&window)
            .ok_or(EngineError::UnknownWindow(window))?;
        for tab in w.tabs {
            self.remove_tab(tab);
        }
        self.emit(EngineEvent::WindowClosed { window });
        Ok(())
    }

    fn open_tab(&mut self, window: WindowId, url: &str, opts: TabOptions) -> Result<TabId> {
        validate_url(url)?;
        let profile = self
            .windows
            .get(&window)
            .ok_or(EngineError::UnknownWindow(window))?
            .profile;
        let tab = TabId(self.id());
        self.tabs.insert(
            tab,
            TabState {
                tab,
                window,
                profile,
                history: vec![HistoryEntry {
                    url: url.to_owned(),
                    title: Self::title_for(url),
                }],
                history_index: 0,
                lifecycle: if opts.background {
                    Lifecycle::Hidden
                } else {
                    Lifecycle::Active
                },
                lite_mode: opts.lite_mode,
                blocked_requests: 0,
            },
        );
        self.windows
            .get_mut(&window)
            .expect("checked above")
            .tabs
            .push(tab);
        self.emit(EngineEvent::TabOpened { tab, window });
        self.commit_current(tab)?;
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
        let profile = self
            .windows
            .get(&window)
            .ok_or(EngineError::UnknownWindow(window))?
            .profile;
        let tab = TabId(self.id());
        self.tabs.insert(
            tab,
            TabState {
                tab,
                window,
                profile,
                history,
                history_index: index,
                lifecycle: Lifecycle::Discarded,
                lite_mode: opts.lite_mode,
                blocked_requests: 0,
            },
        );
        self.windows
            .get_mut(&window)
            .expect("checked")
            .tabs
            .push(tab);
        self.emit(EngineEvent::TabOpened { tab, window });
        Ok(tab)
    }

    fn close_tab(&mut self, tab: TabId) -> Result<()> {
        let window = self
            .tabs
            .get(&tab)
            .ok_or(EngineError::UnknownTab(tab))?
            .window;
        if let Some(w) = self.windows.get_mut(&window) {
            w.tabs.retain(|t| *t != tab);
        }
        self.remove_tab(tab);
        Ok(())
    }

    fn navigate(&mut self, tab: TabId, url: &str) -> Result<()> {
        self.tab_mut(tab)?;
        validate_url(url)?;
        self.ensure_live(tab)?;
        let state = self.tab_mut(tab)?;
        state.history.truncate(state.history_index + 1);
        state.history.push(HistoryEntry {
            url: url.to_owned(),
            title: Self::title_for(url),
        });
        state.history_index += 1;
        self.commit_current(tab)
    }

    fn go_back(&mut self, tab: TabId) -> Result<bool> {
        self.ensure_live(tab)?;
        let state = self.tab_mut(tab)?;
        if state.history_index == 0 {
            return Ok(false);
        }
        state.history_index -= 1;
        self.commit_current(tab)?;
        Ok(true)
    }

    fn go_forward(&mut self, tab: TabId) -> Result<bool> {
        self.ensure_live(tab)?;
        let state = self.tab_mut(tab)?;
        if state.history_index + 1 >= state.history.len() {
            return Ok(false);
        }
        state.history_index += 1;
        self.commit_current(tab)?;
        Ok(true)
    }

    fn set_lifecycle(&mut self, tab: TabId, target: Lifecycle) -> Result<()> {
        let current = self.tab_mut(tab)?.lifecycle;
        if current == target {
            return Ok(());
        }
        if current == Lifecycle::Discarded {
            // Restore first (emits Active + commit), then move to the target.
            self.ensure_live(tab)?;
            if target == Lifecycle::Active {
                return Ok(());
            }
        }
        self.tab_mut(tab)?.lifecycle = target;
        self.emit(EngineEvent::LifecycleChanged {
            tab,
            lifecycle: target,
        });
        Ok(())
    }

    fn tab_state(&self, tab: TabId) -> Result<TabState> {
        self.tabs
            .get(&tab)
            .cloned()
            .ok_or(EngineError::UnknownTab(tab))
    }

    fn devtools_call(&mut self, tab: TabId, method: &str, _params: Value) -> Result<CallId> {
        let state = self.tabs.get(&tab).ok_or(EngineError::UnknownTab(tab))?;
        if state.lifecycle == Lifecycle::Discarded {
            return Err(EngineError::TabDiscarded(tab));
        }
        let call = CallId(self.id());
        let result = self.devtools_reply(tab, method);
        self.emit(EngineEvent::DevToolsResult { call, tab, result });
        Ok(call)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passes_conformance() {
        let mut engine = MockEngine::new();
        dsurf_engine::conformance::run_all(&mut engine, &mut || {});
    }

    #[test]
    fn same_spec_returns_same_profile() {
        let mut e = MockEngine::new();
        let a = e.load_profile(&ProfileSpec::user_default()).unwrap();
        let b = e.load_profile(&ProfileSpec::user_default()).unwrap();
        let agent = e.load_profile(&ProfileSpec::agent()).unwrap();
        assert_eq!(a, b);
        assert_ne!(a, agent);
    }

    #[test]
    fn navigate_restores_discarded_tab() {
        let mut e = MockEngine::new();
        let p = e.load_profile(&ProfileSpec::user_default()).unwrap();
        let w = e.open_window(p).unwrap();
        let t = e
            .open_tab(w, "https://a.test/", TabOptions::default())
            .unwrap();
        e.set_lifecycle(t, Lifecycle::Discarded).unwrap();
        e.navigate(t, "https://b.test/").unwrap();
        let s = e.tab_state(t).unwrap();
        assert_eq!(s.lifecycle, Lifecycle::Active);
        assert_eq!(s.history.len(), 2);
    }

    #[test]
    fn unknown_devtools_method_is_an_error_reply_not_a_call_error() {
        let mut e = MockEngine::new();
        let p = e.load_profile(&ProfileSpec::user_default()).unwrap();
        let w = e.open_window(p).unwrap();
        let t = e.open_tab(w, "about:blank", TabOptions::default()).unwrap();
        assert!(e.devtools_call(t, "No.such", Value::Null).is_ok());
    }
}
