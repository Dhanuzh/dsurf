//! Conformance suite every [`Engine`] backend must pass.
//!
//! Backends call [`run_all`] from their own tests:
//!
//! ```ignore
//! let mut engine = MockEngine::new();
//! dsurf_engine::conformance::run_all(&mut engine, &mut || {});
//! ```
//!
//! `pump` drives the backend's event loop for asynchronous backends (CEF runs
//! a message loop); synchronous backends pass a no-op. The suite reuses one
//! engine instance because CEF can only be initialised once per process; each
//! check creates and unloads its own ephemeral profile.
//!
//! Checks that depend on optional capabilities (for example history-preserving
//! discard) read [`Capabilities`] and assert the weaker guarantee when the
//! capability is absent, so a backend cannot silently claim a capability it
//! lacks.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::json;

use crate::{
    Engine, EngineError, EngineEvent, Lifecycle, ProfileId, ProfilePurpose, ProfileSpec,
    ProfileStorage, TabId, TabOptions,
};

const WAIT_TIMEOUT: Duration = Duration::from_secs(10);

/// Run every check. Panics with a descriptive message on the first failure.
pub fn run_all(engine: &mut dyn Engine, pump: &mut dyn FnMut()) {
    let mut h = Harness::new(engine, pump);
    profiles_load_and_unload(&mut h);
    agent_profile_is_isolated(&mut h);
    navigation_and_history(&mut h);
    forward_history_cleared_on_navigate(&mut h);
    lifecycle_freeze_and_resume(&mut h);
    discard_and_restore(&mut h);
    restore_tab_is_lazy(&mut h);
    devtools_call_round_trip(&mut h);
    devtools_refused_on_discarded_tab(&mut h);
    close_window_closes_tabs(&mut h);
    rejects_invalid_input(&mut h);
}

/// Test harness: wraps an engine, captures its events, pumps its loop.
pub struct Harness<'a> {
    pub engine: &'a mut dyn Engine,
    pump: &'a mut dyn FnMut(),
    events: Arc<Mutex<Vec<EngineEvent>>>,
    next_profile: u32,
}

impl std::fmt::Debug for Harness<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Harness").finish_non_exhaustive()
    }
}

impl<'a> Harness<'a> {
    pub fn new(engine: &'a mut dyn Engine, pump: &'a mut dyn FnMut()) -> Self {
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&events);
        engine.set_event_sink(Box::new(move |e| sink.lock().expect("event log").push(e)));
        Self {
            engine,
            pump,
            events,
            next_profile: 0,
        }
    }

    /// Clear captured events.
    pub fn clear_events(&self) {
        self.events.lock().expect("event log").clear();
    }

    /// Pump until `pred` matches a captured event, or panic after a timeout.
    pub fn wait_for(&mut self, what: &str, pred: impl Fn(&EngineEvent) -> bool) -> EngineEvent {
        let start = Instant::now();
        loop {
            if let Some(e) = self
                .events
                .lock()
                .expect("event log")
                .iter()
                .find(|e| pred(e))
            {
                return e.clone();
            }
            assert!(
                start.elapsed() < WAIT_TIMEOUT,
                "timed out waiting for {what}"
            );
            (self.pump)();
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Navigate and wait for the commit.
    pub fn navigate(&mut self, tab: TabId, url: &str) {
        self.clear_events();
        self.engine.navigate(tab, url).expect("navigate");
        self.wait_for(&format!("commit of {url}"), |e| {
            matches!(e, EngineEvent::NavigationCommitted { tab: t, url: u } if *t == tab && u == url)
        });
    }

    /// Go back and wait for the commit of `expect_url`.
    pub fn back(&mut self, tab: TabId, expect_url: &str) {
        self.clear_events();
        assert!(
            self.engine.go_back(tab).expect("go_back"),
            "nothing to go back to"
        );
        self.wait_for(&format!("back to {expect_url}"), |e| {
            matches!(e, EngineEvent::NavigationCommitted { tab: t, url } if *t == tab && url == expect_url)
        });
    }

    /// Go forward and wait for the commit of `expect_url`.
    pub fn forward(&mut self, tab: TabId, expect_url: &str) {
        self.clear_events();
        assert!(
            self.engine.go_forward(tab).expect("go_forward"),
            "nothing to go forward to"
        );
        self.wait_for(&format!("forward to {expect_url}"), |e| {
            matches!(e, EngineEvent::NavigationCommitted { tab: t, url } if *t == tab && url == expect_url)
        });
    }

    /// Load a fresh ephemeral profile for one check.
    pub fn fresh_profile(&mut self, purpose: ProfilePurpose) -> ProfileId {
        self.next_profile += 1;
        let spec = ProfileSpec {
            name: format!("conformance-{}", self.next_profile),
            purpose,
            storage: ProfileStorage::Ephemeral,
        };
        self.engine.load_profile(&spec).expect("load profile")
    }

    /// Open a window plus one tab at `url`, waiting for the first commit.
    pub fn window_with_tab(&mut self, profile: ProfileId, url: &str) -> (crate::WindowId, TabId) {
        let window = self.engine.open_window(profile).expect("open window");
        self.clear_events();
        let tab = self
            .engine
            .open_tab(window, url, TabOptions::default())
            .expect("open tab");
        self.wait_for(
            "first commit",
            |e| matches!(e, EngineEvent::NavigationCommitted { tab: t, .. } if *t == tab),
        );
        (window, tab)
    }

    fn teardown(&mut self, window: crate::WindowId, profile: ProfileId) {
        self.engine.close_window(window).expect("close window");
        self.engine.unload_profile(profile).expect("unload profile");
    }
}

pub fn profiles_load_and_unload(h: &mut Harness<'_>) {
    let p = h.fresh_profile(ProfilePurpose::User);
    let w = h.engine.open_window(p).expect("open window");
    assert_eq!(
        h.engine.unload_profile(p),
        Err(EngineError::ProfileInUse(p)),
        "unloading a profile with open windows must fail"
    );
    h.engine.close_window(w).expect("close window");
    h.engine.unload_profile(p).expect("unload after close");
    assert_eq!(
        h.engine.open_window(p),
        Err(EngineError::UnknownProfile(p)),
        "unloaded profile must not accept windows"
    );
}

pub fn agent_profile_is_isolated(h: &mut Harness<'_>) {
    let user = h.fresh_profile(ProfilePurpose::User);
    let agent = h.fresh_profile(ProfilePurpose::Agent);
    assert_ne!(user, agent, "agent and user profiles must be distinct");
    h.engine.unload_profile(agent).expect("unload agent");
    h.engine.unload_profile(user).expect("unload user");
}

pub fn navigation_and_history(h: &mut Harness<'_>) {
    let p = h.fresh_profile(ProfilePurpose::User);
    let (w, tab) = h.window_with_tab(p, "about:blank");
    h.navigate(tab, "https://a.test/");
    h.navigate(tab, "https://b.test/");

    let s = h.engine.tab_state(tab).expect("state");
    let urls: Vec<_> = s.history.iter().map(|e| e.url.as_str()).collect();
    assert_eq!(urls, ["about:blank", "https://a.test/", "https://b.test/"]);
    assert_eq!(s.history_index, 2);

    h.back(tab, "https://a.test/");
    assert_eq!(h.engine.tab_state(tab).expect("state").history_index, 1);

    h.forward(tab, "https://b.test/");
    assert_eq!(h.engine.tab_state(tab).expect("state").history_index, 2);
    assert!(!h.engine.go_forward(tab).expect("forward at end"));
    h.teardown(w, p);
}

pub fn forward_history_cleared_on_navigate(h: &mut Harness<'_>) {
    let p = h.fresh_profile(ProfilePurpose::User);
    let (w, tab) = h.window_with_tab(p, "https://a.test/");
    h.navigate(tab, "https://b.test/");
    h.back(tab, "https://a.test/");
    h.navigate(tab, "https://c.test/");
    let s = h.engine.tab_state(tab).expect("state");
    let urls: Vec<_> = s.history.iter().map(|e| e.url.as_str()).collect();
    assert_eq!(urls, ["https://a.test/", "https://c.test/"]);
    h.teardown(w, p);
}

pub fn lifecycle_freeze_and_resume(h: &mut Harness<'_>) {
    let p = h.fresh_profile(ProfilePurpose::User);
    let (w, tab) = h.window_with_tab(p, "https://a.test/");
    for target in [Lifecycle::Hidden, Lifecycle::Frozen, Lifecycle::Active] {
        h.clear_events();
        h.engine.set_lifecycle(tab, target).expect("set lifecycle");
        h.wait_for("lifecycle change", |e| {
            matches!(e, EngineEvent::LifecycleChanged { tab: t, lifecycle } if *t == tab && *lifecycle == target)
        });
        assert_eq!(h.engine.tab_state(tab).expect("state").lifecycle, target);
    }
    h.teardown(w, p);
}

pub fn discard_and_restore(h: &mut Harness<'_>) {
    let caps = h.engine.capabilities();
    let p = h.fresh_profile(ProfilePurpose::User);
    let (w, tab) = h.window_with_tab(p, "https://a.test/");
    h.navigate(tab, "https://b.test/");
    let before = h.engine.tab_state(tab).expect("state");

    h.engine
        .set_lifecycle(tab, Lifecycle::Discarded)
        .expect("discard");
    let discarded = h.engine.tab_state(tab).expect("state of discarded tab");
    assert_eq!(discarded.lifecycle, Lifecycle::Discarded);
    assert_eq!(
        discarded.current().url,
        before.current().url,
        "discarded tab must remember its URL"
    );

    h.clear_events();
    h.engine
        .set_lifecycle(tab, Lifecycle::Active)
        .expect("restore");
    h.wait_for("restore commit", |e| {
        matches!(e, EngineEvent::NavigationCommitted { tab: t, url } if *t == tab && url == "https://b.test/")
    });
    let after = h.engine.tab_state(tab).expect("state");
    assert_eq!(after.lifecycle, Lifecycle::Active);
    assert_eq!(after.current().url, before.current().url);
    if caps.discard_preserves_history {
        // Compare URLs, not titles: real pages may retitle themselves on reload.
        let urls = |s: &crate::TabState| -> Vec<String> {
            s.history.iter().map(|e| e.url.clone()).collect()
        };
        assert_eq!(
            urls(&after),
            urls(&before),
            "backend claims history-preserving discard"
        );
        assert_eq!(after.history_index, before.history_index);
        // History must also be usable: going back from a restored tab works.
        h.back(tab, "https://a.test/");
        h.forward(tab, "https://b.test/");
        let again = h.engine.tab_state(tab).expect("state");
        assert_eq!(
            urls(&again),
            urls(&before),
            "history intact after back/forward"
        );
    }
    h.teardown(w, p);
}

pub fn restore_tab_is_lazy(h: &mut Harness<'_>) {
    let p = h.fresh_profile(ProfilePurpose::User);
    let w = h.engine.open_window(p).expect("window");
    let history = vec![
        crate::HistoryEntry {
            url: "https://a.test/".into(),
            title: "A".into(),
        },
        crate::HistoryEntry {
            url: "https://b.test/".into(),
            title: "B".into(),
        },
    ];
    assert!(
        h.engine
            .restore_tab(w, Vec::new(), 0, TabOptions::default())
            .is_err(),
        "empty history must be rejected"
    );
    let tab = h
        .engine
        .restore_tab(w, history.clone(), 1, TabOptions::default())
        .expect("restore_tab");
    let s = h.engine.tab_state(tab).expect("state");
    assert_eq!(
        s.lifecycle,
        Lifecycle::Discarded,
        "restored tabs must not load"
    );
    assert_eq!(s.history, history);
    assert_eq!(s.history_index, 1);

    h.clear_events();
    h.engine
        .set_lifecycle(tab, Lifecycle::Active)
        .expect("activate");
    h.wait_for("restored tab loads", |e| {
        matches!(e, EngineEvent::NavigationCommitted { tab: t, url } if *t == tab && url == "https://b.test/")
    });
    h.back(tab, "https://a.test/");
    h.teardown(w, p);
}

pub fn devtools_call_round_trip(h: &mut Harness<'_>) {
    let p = h.fresh_profile(ProfilePurpose::User);
    let (w, tab) = h.window_with_tab(p, "https://a.test/");
    h.clear_events();
    let call = h
        .engine
        .devtools_call(tab, "Browser.getVersion", json!({}))
        .expect("devtools call");
    let reply = h.wait_for(
        "devtools reply",
        |e| matches!(e, EngineEvent::DevToolsResult { call: c, .. } if *c == call),
    );
    let EngineEvent::DevToolsResult { tab: t, result, .. } = reply else {
        unreachable!()
    };
    assert_eq!(t, tab);
    let value = result.expect("Browser.getVersion must succeed");
    assert!(
        value.get("product").is_some(),
        "reply must include `product`: {value}"
    );
    h.teardown(w, p);
}

pub fn devtools_refused_on_discarded_tab(h: &mut Harness<'_>) {
    let p = h.fresh_profile(ProfilePurpose::User);
    let (w, tab) = h.window_with_tab(p, "https://a.test/");
    h.engine
        .set_lifecycle(tab, Lifecycle::Discarded)
        .expect("discard");
    assert_eq!(
        h.engine.devtools_call(tab, "Browser.getVersion", json!({})),
        Err(EngineError::TabDiscarded(tab))
    );
    h.teardown(w, p);
}

pub fn close_window_closes_tabs(h: &mut Harness<'_>) {
    let p = h.fresh_profile(ProfilePurpose::User);
    let (w, t1) = h.window_with_tab(p, "https://a.test/");
    let t2 = h
        .engine
        .open_tab(
            w,
            "https://b.test/",
            TabOptions {
                background: true,
                lite_mode: true,
                ..TabOptions::default()
            },
        )
        .expect("second tab");
    assert!(h.engine.tab_state(t2).expect("state").lite_mode);
    h.clear_events();
    h.engine.close_window(w).expect("close window");
    for tab in [t1, t2] {
        h.wait_for(
            "tab closed",
            |e| matches!(e, EngineEvent::TabClosed { tab: t } if *t == tab),
        );
        assert_eq!(h.engine.tab_state(tab), Err(EngineError::UnknownTab(tab)));
    }
    h.engine.unload_profile(p).expect("unload");
}

pub fn rejects_invalid_input(h: &mut Harness<'_>) {
    let p = h.fresh_profile(ProfilePurpose::User);
    let (w, tab) = h.window_with_tab(p, "https://a.test/");
    assert!(matches!(
        h.engine.navigate(tab, "not a url"),
        Err(EngineError::InvalidUrl(_))
    ));
    assert!(matches!(
        h.engine
            .open_tab(w, "javascript:alert(1)", TabOptions::default()),
        Err(EngineError::InvalidUrl(_))
    ));
    let ghost = TabId(u64::MAX);
    assert_eq!(
        h.engine.navigate(ghost, "https://a.test/"),
        Err(EngineError::UnknownTab(ghost))
    );
    h.teardown(w, p);
}
