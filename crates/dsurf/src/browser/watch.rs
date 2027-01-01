//! A part of a page you picked: shown live on its tab, or watched for
//! changes. The tab itself is read (and, for a watch, loaded again while it
//! is in the background), so sign-ins work and nothing else is contacted.

use serde::{Deserialize, Serialize};

use super::*;

/// Most at a time.
const MAX: usize = 40;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Watch {
    url: String,
    title: String,
    /// CSS path of the part.
    path: String,
    /// Its text when last told (watch) or read (live).
    last: String,
    /// Minutes between loads; 0 = only shown on the tab.
    every: u32,
    #[serde(default)]
    next: u64,
    #[serde(default)]
    changed: bool,
    /// A new text, told once it is read twice (pages say "Loading…" first).
    #[serde(skip)]
    maybe: Option<String>,
    #[serde(skip)]
    tab: Option<TabId>,
}

impl Watch {
    /// Take the part's text. True when a change is to be told.
    fn read(&mut self, text: &str) -> bool {
        if text.is_empty() || text == self.last {
            self.maybe = None;
            return false;
        }
        if self.every == 0 {
            text.clone_into(&mut self.last);
            return false;
        }
        if self.maybe.as_deref() != Some(text) {
            self.maybe = Some(text.to_owned());
            return false;
        }
        self.maybe = None;
        text.clone_into(&mut self.last);
        self.changed = true;
        true
    }
}

/// What a click in the page is for (see `PICK_SCRIPT`).
#[derive(Debug, Clone, Copy)]
pub(super) struct PickFor {
    pub tab: TabId,
    pub every: u32,
}

impl Browser {
    pub fn set_watches_path(&mut self, path: PathBuf) {
        self.watches = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        self.watches_path = path;
    }

    fn save_watches(&self) {
        if !self.watches_path.as_os_str().is_empty() {
            crate::bgwrite::save(
                &self.watches_path,
                &serde_json::to_vec(&self.watches).unwrap_or_default(),
            );
        }
    }

    /// For the sidebar: `{text, every, changed}`, or null.
    pub(super) fn watch_json(&self, tab: TabId) -> Value {
        self.watches
            .iter()
            .find(|w| w.tab == Some(tab))
            .map_or(Value::Null, |w| {
                json!({
                    "text": w.last.chars().take(60).collect::<String>(),
                    "every": w.every, "changed": w.changed,
                })
            })
    }

    /// A page finished loading.
    pub(super) fn watch_loaded(&mut self, engine: &mut WebEngine, tab: TabId) {
        if self.watches.is_empty() {
            return;
        }
        if !self.watches.iter().any(|w| w.tab == Some(tab)) {
            let Ok(url) = engine.tab_state(tab).map(|s| s.current().url.clone()) else {
                return;
            };
            let private = self
                .window_of(tab)
                .is_none_or(|w| self.private_windows.contains(&w));
            // After a restart: the tab at the address it was picked on.
            match self
                .watches
                .iter_mut()
                .find(|w| !private && w.tab.is_none() && w.url == url)
            {
                Some(w) => w.tab = Some(tab),
                None => return,
            }
        }
        self.watch_read(engine, tab);
    }

    fn watch_read(&mut self, engine: &mut WebEngine, tab: TabId) {
        let Some(w) = self.watches.iter().find(|w| w.tab == Some(tab)) else {
            return;
        };
        let js = format!(
            "(() => {{ try {{ const e = document.querySelector({}); return e ? (e.innerText || e.textContent || '').trim().replace(/\\s+/g, ' ').slice(0, 300) : ''; }} catch (_) {{ return ''; }} }})()",
            json!(w.path)
        );
        if let Ok(call) = engine.devtools_call(
            tab,
            "Runtime.evaluate",
            json!({"expression": js, "returnByValue": true}),
        ) {
            self.watch_calls.insert(call, tab);
        }
    }

    pub(super) fn watch_text(&mut self, engine: &WebEngine, tab: TabId, text: &str) {
        let Some(w) = self.watches.iter_mut().find(|w| w.tab == Some(tab)) else {
            return;
        };
        let before = w.last.clone();
        let tell = w.read(text);
        if w.last == before {
            return;
        }
        let (title, now) = (w.title.clone(), w.last.chars().take(80).collect::<String>());
        self.save_watches();
        self.mark(tab);
        if tell
            && !self.hidden_tab(tab)
            && let Some(window) = self.user_window()
        {
            let t = json!(format!("{title} changed: {now}"));
            let a = json!({"label": "Show", "cmd": "media_focus", "args": {"tab": tab.0}, "stay": 12000});
            engine.ui_execute(window, &format!("window.dsurf && dsurf.toast({t}, {a})"));
        }
    }

    /// Now and then: read live parts, load what is due.
    pub(super) fn watch_tick(&mut self, engine: &mut WebEngine) {
        if self.watches.is_empty() {
            return;
        }
        let now = now_secs();
        let visible: HashSet<TabId> = self.windows.values().flat_map(Model::visible).collect();
        let mut read = Vec::new();
        for w in &mut self.watches {
            let Some(tab) = w.tab else { continue };
            let Ok(state) = engine.tab_state(tab) else {
                // Closed; it comes back with the page.
                w.tab = None;
                continue;
            };
            if visible.contains(&tab) && w.changed {
                w.changed = false;
                self.dirty.extend(self.windows.keys());
            }
            if state.lifecycle == Lifecycle::Discarded {
                continue;
            }
            let due = w.every > 0
                && w.next <= now
                && !visible.contains(&tab)
                && !self.playing.contains(&tab)
                && !engine.is_in_call(tab);
            if due {
                w.next = now + u64::from(w.every) * 60;
                // Never over something typed into the page.
                let _ = engine.devtools_call(
                    tab,
                    "Runtime.evaluate",
                    json!({"expression": "[...document.querySelectorAll('input:not([type=hidden]),textarea')].some(e => e.value !== e.defaultValue) || document.querySelector('[contenteditable]:focus') || location.reload()"}),
                );
            } else {
                read.push(tab);
            }
        }
        for t in read {
            self.watch_read(engine, t);
        }
    }

    /// The user clicked the part in the page. The path alone is taken from
    /// the page; the text is read by dsurf.
    pub(super) fn watch_picked(&mut self, engine: &mut WebEngine, p: PickFor, path: &str) {
        let Ok(state) = engine.tab_state(p.tab) else {
            return;
        };
        if path.is_empty() || path.len() > 600 {
            return;
        }
        let cur = state.current();
        self.watches.retain(|w| w.tab != Some(p.tab));
        if self.watches.len() >= MAX {
            let old = self
                .watches
                .iter()
                .position(|w| w.tab.is_none())
                .unwrap_or(0);
            self.watches.remove(old);
        }
        self.watches.push(Watch {
            url: cur.url.clone(),
            title: cur.title.chars().take(60).collect(),
            path: path.to_owned(),
            every: p.every,
            next: now_secs() + u64::from(p.every) * 60,
            tab: Some(p.tab),
            ..Watch::default()
        });
        // The first text is the one to compare with.
        if let Some(w) = self.watches.last_mut() {
            w.maybe = None;
        }
        self.watch_first.insert(p.tab);
        self.watch_read(engine, p.tab);
        if let Some(window) = self.window_of(p.tab) {
            let what = if p.every > 0 {
                "dsurf tells you when this changes, while the tab stays open"
            } else {
                "Shown on the tab from now on"
            };
            self.toast(engine, window, what);
        }
    }

    /// The text read right after picking.
    pub(super) fn watch_start(&mut self, tab: TabId, text: &str) {
        if let Some(w) = self.watches.iter_mut().find(|w| w.tab == Some(tab)) {
            text.clone_into(&mut w.last);
            self.save_watches();
            self.mark(tab);
        }
    }

    pub(super) fn run_watch(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        cmd: &str,
        v: &Value,
        tab: Option<TabId>,
    ) -> Option<bool> {
        match cmd {
            "watch_pick" => {
                let tab = tab?;
                if self.private_windows.contains(&window) {
                    self.toast(engine, window, "Not in a private window");
                    return Some(false);
                }
                let web = engine
                    .tab_state(tab)
                    .is_ok_and(|s| s.current().url.starts_with("http"));
                if !web {
                    self.toast(engine, window, "Open a web page first");
                    return Some(false);
                }
                let every = match v["every"].as_u64().unwrap_or(0) {
                    0 => 0,
                    n => u32::try_from(n.clamp(5, 7 * 1440)).unwrap_or(60),
                };
                if let Some(m) = self.windows.get_mut(&window)
                    && m.activate(tab)
                {
                    self.apply(engine, window);
                }
                self.pick_for = Some(PickFor { tab, every });
                self.start_pick(engine, tab);
                self.toast(engine, window, "Click the part of the page (Esc cancels)");
            }
            "watch_stop" => {
                self.watches.retain(|w| w.tab != tab);
                self.save_watches();
                self.dirty.insert(window);
            }
            _ => return None,
        }
        Some(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_told_once_and_only_when_it_stays() {
        let mut w = Watch {
            last: "Open".into(),
            every: 15,
            ..Watch::default()
        };
        assert!(!w.read("Open") && !w.read(""));
        // A page that says "Loading…" for a moment did not change.
        assert!(!w.read("Loading…") && !w.read("Open"));
        assert!(!w.read("Merged") && w.read("Merged"));
        assert!(w.changed && !w.read("Merged"));
        // Shown on the tab: always the newest, never told.
        let mut live = Watch::default();
        assert!(!live.read("3 open"));
        assert_eq!(live.last, "3 open");
    }
}
