//! Session save/restore.
//!
//! Restored tabs come back **discarded**: history only, no renderer. Only the
//! active tab of each window loads, so restoring 50 tabs costs one renderer.

use std::path::Path;

use dsurf_engine::{Engine, HistoryEntry, Lifecycle, TabId, TabOptions, WindowId};
use serde::{Deserialize, Serialize};

/// Session file format version.
pub const VERSION: u32 = 1;

/// Never persist more than this many entries per tab.
const MAX_HISTORY: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabSession {
    pub history: Vec<HistoryEntry>,
    pub index: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowSession {
    pub tabs: Vec<TabSession>,
    /// Index into `tabs` of the tab to load on restore.
    pub active: usize,
    /// Workspaces, essentials and split view (Zen UI), by index into `tabs`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<crate::model::Layout>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Session {
    pub version: u32,
    pub windows: Vec<WindowSession>,
}

impl Session {
    /// Snapshot tabs from the engine. `windows` lists each window's tabs in
    /// display order plus its active tab. Tabs that fail to snapshot are
    /// skipped; internal pages (`about:`, `devtools:`) are not saved.
    pub fn capture(engine: &dyn Engine, windows: &[(Vec<TabId>, Option<TabId>)]) -> Self {
        let windows = windows
            .iter()
            .filter_map(|(tabs, active)| {
                let mut out = Vec::new();
                let mut active_idx = 0;
                for &tab in tabs {
                    let Ok(state) = engine.tab_state(tab) else {
                        continue;
                    };
                    let Some(ts) = trim(state.history, state.history_index) else {
                        continue;
                    };
                    if Some(tab) == *active {
                        active_idx = out.len();
                    }
                    out.push(ts);
                }
                (!out.is_empty()).then_some(WindowSession {
                    tabs: out,
                    active: active_idx,
                    layout: None,
                })
            })
            .collect();
        Self {
            version: VERSION,
            windows,
        }
    }

    /// Snapshot windows driven by a [`crate::model::Model`]: tabs are saved
    /// in [`crate::model::Model::all_tabs`] order and the layout keeps
    /// workspaces, essentials and split view.
    pub fn capture_models(engine: &dyn Engine, models: &[&crate::model::Model]) -> Self {
        let mut windows = Vec::new();
        for m in models {
            let mut out = Vec::new();
            let mut saved = Vec::new();
            for tab in m.all_tabs() {
                let Ok(state) = engine.tab_state(tab) else {
                    continue;
                };
                let Some(ts) = trim(state.history, state.history_index) else {
                    continue;
                };
                saved.push(tab);
                out.push(ts);
            }
            if out.is_empty() {
                continue;
            }
            let index_of = |t: TabId| saved.iter().position(|s| *s == t);
            let active = m.active().and_then(index_of).unwrap_or(0);
            windows.push(WindowSession {
                tabs: out,
                active,
                layout: Some(m.to_layout(index_of)),
            });
        }
        Self {
            version: VERSION,
            windows,
        }
    }

    /// Recreate windows and tabs. Returns, per window, (window, tabs, active).
    pub fn restore(
        &self,
        engine: &mut dyn Engine,
        profile: dsurf_engine::ProfileId,
    ) -> dsurf_engine::Result<Vec<(WindowId, Vec<TabId>, TabId)>> {
        self.restore_with(engine, profile, &mut |_, _| None)
    }

    /// [`Session::restore`], putting each workspace's tabs in that
    /// workspace's profile: `resolve(engine, name)` loads a profile by name
    /// (`None` = the window's profile).
    pub fn restore_with(
        &self,
        engine: &mut dyn Engine,
        profile: dsurf_engine::ProfileId,
        resolve: &mut dyn FnMut(&mut dyn Engine, &str) -> Option<dsurf_engine::ProfileId>,
    ) -> dsurf_engine::Result<Vec<(WindowId, Vec<TabId>, TabId)>> {
        let mut out = Vec::new();
        for w in &self.windows {
            if w.tabs.is_empty() {
                continue;
            }
            // Saved tab index → profile of the workspace holding it.
            let mut tab_profile = std::collections::HashMap::new();
            for wl in w.layout.iter().flat_map(|l| &l.workspaces) {
                if wl.profile.is_empty() {
                    continue;
                }
                if let Some(p) = resolve(engine, &wl.profile) {
                    for i in wl.tab_indices() {
                        tab_profile.insert(i, p);
                    }
                }
            }
            let window = engine.open_window(profile)?;
            let mut tabs = Vec::new();
            for (i, t) in w.tabs.iter().enumerate() {
                let opts = TabOptions {
                    profile: tab_profile.get(&i).copied(),
                    ..TabOptions::default()
                };
                if let Ok(tab) = engine.restore_tab(window, t.history.clone(), t.index, opts) {
                    tabs.push(tab);
                }
            }
            let Some(&active) = tabs.get(w.active.min(tabs.len().saturating_sub(1))) else {
                engine.close_window(window)?;
                continue;
            };
            engine.set_lifecycle(active, Lifecycle::Active)?;
            out.push((window, tabs, active));
        }
        Ok(out)
    }

    pub fn tab_count(&self) -> usize {
        self.windows.iter().map(|w| w.tabs.len()).sum()
    }

    /// Load from disk. A missing, corrupt or future-version file yields `None`.
    /// The saved session; if that file is missing or damaged (dsurf or
    /// Windows stopped mid-write), the copy saved before it.
    pub fn load(path: &Path) -> Option<Self> {
        let read = |p: &Path| -> Option<Self> {
            let bytes = std::fs::read(p).ok()?;
            let s: Session = serde_json::from_slice(&bytes).ok()?;
            (s.version == VERSION).then_some(s)
        };
        read(path).or_else(|| read(&path.with_extension("bak")))
    }

    /// Atomic write (temp file + rename).
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("tmp");
        {
            use std::io::Write as _;
            let mut f = std::fs::File::create(&tmp)?;
            f.write_all(&serde_json::to_vec(self).expect("session serializes"))?;
            // On disk before it replaces the old one (power loss, restart).
            f.sync_all()?;
        }
        // The last good session stays as a fallback.
        if std::fs::metadata(path).is_ok_and(|m| m.len() > 0) {
            let _ = std::fs::copy(path, path.with_extension("bak"));
        }
        std::fs::rename(&tmp, path)
    }
}

/// Drop internal pages and cap history length around the current entry.
fn trim(history: Vec<HistoryEntry>, index: usize) -> Option<TabSession> {
    let keep = |e: &HistoryEntry| {
        !(e.url.starts_with("about:")
            || e.url.starts_with("devtools:")
            || e.url.starts_with("chrome:")
            || e.url.starts_with("data:"))
    };
    let current_url = history.get(index)?.url.clone();
    let mut new_index = None;
    let mut kept = Vec::new();
    for (i, e) in history.into_iter().enumerate() {
        if keep(&e) {
            if i == index {
                new_index = Some(kept.len());
            }
            kept.push(e);
        }
    }
    let mut index = match new_index {
        Some(i) => i,
        None if keep(&HistoryEntry {
            url: current_url,
            title: String::new(),
        }) =>
        {
            return None;
        }
        None => kept.len().checked_sub(1)?, // current page was internal
    };
    if kept.len() > MAX_HISTORY {
        let start = index
            .saturating_sub(MAX_HISTORY / 2)
            .min(kept.len() - MAX_HISTORY);
        kept = kept[start..start + MAX_HISTORY].to_vec();
        index -= start;
    }
    Some(TabSession {
        history: kept,
        index,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsurf_engine::ProfileSpec;
    use dsurf_engine_mock::MockEngine;

    fn e(url: &str) -> HistoryEntry {
        HistoryEntry {
            url: url.into(),
            title: String::new(),
        }
    }

    #[test]
    fn capture_save_load_restore_round_trip() {
        let mut engine = MockEngine::new();
        let p = engine.load_profile(&ProfileSpec::user_default()).unwrap();
        let w = engine.open_window(p).unwrap();
        let a = engine
            .open_tab(w, "https://a.test/", TabOptions::default())
            .unwrap();
        engine.navigate(a, "https://a2.test/").unwrap();
        let b = engine
            .open_tab(w, "https://b.test/", TabOptions::default())
            .unwrap();
        let blank = engine
            .open_tab(w, "about:blank", TabOptions::default())
            .unwrap();

        let s = Session::capture(&engine, &[(vec![a, b, blank], Some(b))]);
        assert_eq!(s.tab_count(), 2, "about:blank tab is not saved");
        assert_eq!(s.windows[0].active, 1);

        let path = std::env::temp_dir().join(format!("dsurf-session-{}.json", std::process::id()));
        s.save(&path).unwrap();
        let loaded = Session::load(&path).unwrap();
        assert_eq!(loaded, s);
        let _ = std::fs::remove_file(&path);

        let mut fresh = MockEngine::new();
        let p2 = fresh.load_profile(&ProfileSpec::user_default()).unwrap();
        let restored = loaded.restore(&mut fresh, p2).unwrap();
        let (_, tabs, active) = &restored[0];
        assert_eq!(tabs.len(), 2);
        assert_eq!(
            fresh.tab_state(*active).unwrap().lifecycle,
            Lifecycle::Active
        );
        assert_eq!(
            fresh.tab_state(*active).unwrap().current().url,
            "https://b.test/"
        );
        let other = fresh.tab_state(tabs[0]).unwrap();
        assert_eq!(
            other.lifecycle,
            Lifecycle::Discarded,
            "inactive tabs restore asleep"
        );
        assert_eq!(other.history.len(), 2);
        assert_eq!(other.history_index, 1);
    }

    #[test]
    fn corrupt_or_future_files_are_ignored() {
        let dir = std::env::temp_dir();
        let bad = dir.join(format!("dsurf-session-bad-{}.json", std::process::id()));
        std::fs::write(&bad, b"{not json").unwrap();
        assert!(Session::load(&bad).is_none());
        std::fs::write(&bad, br#"{"version":99,"windows":[]}"#).unwrap();
        assert!(Session::load(&bad).is_none());
        let _ = std::fs::remove_file(&bad);
        assert!(Session::load(&dir.join("does-not-exist.json")).is_none());
    }

    #[test]
    fn damaged_session_falls_back_to_last_good_copy() {
        let dir = std::env::temp_dir().join(format!("dsurf-session-bak-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("session.json");
        let s = Session {
            version: VERSION,
            ..Session::default()
        };
        s.save(&path).unwrap();
        s.save(&path).unwrap();
        assert!(path.with_extension("bak").exists(), "last good copy kept");
        // Killed mid-write: the main file is cut short.
        std::fs::write(&path, b"{\"version\":").unwrap();
        assert!(Session::load(&path).is_some(), "loads the .bak");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn trim_drops_internal_pages_and_caps_length() {
        let t = trim(
            vec![
                e("about:blank"),
                e("https://a.test/"),
                e("chrome://settings"),
            ],
            2,
        )
        .unwrap();
        assert_eq!(t.history, vec![e("https://a.test/")]);
        assert_eq!(t.index, 0);

        let long: Vec<_> = (0..200)
            .map(|i| e(&format!("https://x.test/{i}")))
            .collect();
        let t = trim(long, 150).unwrap();
        assert_eq!(t.history.len(), MAX_HISTORY);
        assert_eq!(t.history[t.index].url, "https://x.test/150");

        assert!(trim(vec![e("about:blank")], 0).is_none());
    }
}
