//! Saved tabs: the tabs of a space or a folder kept under a name and
//! closed, to be opened again in one go (Library › Saved tabs). Kept per
//! profile in `dsurf-tab-sets.json`; nothing is closed before it is on disk.

use serde::{Deserialize, Serialize};

use super::*;

const FILE: &str = "dsurf-tab-sets.json";

/// Sets kept per profile, and tabs per set.
const MAX_SETS: usize = 200;
const MAX_TABS: usize = 200;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedTab {
    pub url: String,
    #[serde(default)]
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct TabSet {
    pub id: u64,
    pub name: String,
    /// Unix seconds.
    #[serde(default)]
    pub at: u64,
    pub tabs: Vec<SavedTab>,
}

/// Put `tabs` in `sets` under `name` (a set of that name is replaced);
/// the new set's id.
fn put(sets: &mut Vec<TabSet>, name: &str, tabs: Vec<SavedTab>, now: u64) -> u64 {
    let id = sets
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(name))
        .map_or_else(
            || sets.iter().map(|s| s.id).max().unwrap_or(0) + 1,
            |s| s.id,
        );
    sets.retain(|s| s.id != id);
    sets.insert(
        0,
        TabSet {
            id,
            name: name.to_owned(),
            at: now,
            tabs,
        },
    );
    id
}

/// For the command bar: sets whose name holds every word of `query` (the
/// whole set), then single saved pages that do.
fn find(sets: &[TabSet], query: &str, most: usize) -> Vec<Value> {
    let q = query.to_lowercase();
    let words: Vec<&str> = q.split_whitespace().collect();
    let has = |t: &str| {
        let t = t.to_lowercase();
        words.iter().all(|w| t.contains(w))
    };
    if words.is_empty() {
        return Vec::new();
    }
    let whole = sets
        .iter()
        .filter(|s| has(&s.name))
        .map(|s| json!({"id": s.id, "name": s.name, "n": s.tabs.len()}));
    let pages = sets.iter().flat_map(|s| {
        s.tabs
            .iter()
            .filter(|t| has(&format!("{} {}", t.title, t.url)))
            .map(|t| json!({"name": s.name, "title": t.title, "url": t.url}))
    });
    whole.chain(pages).take(most).collect()
}

impl Browser {
    pub(super) fn tab_sets_search(&self, key: &str, query: &str) -> Vec<Value> {
        find(&self.sets_of(key), query, 5)
    }

    /// Profile `key`'s sets, read from disk the first time.
    fn sets_of(&self, key: &str) -> Vec<TabSet> {
        if let Some(s) = self.tab_sets.borrow().get(key) {
            return s.clone();
        }
        let dir = self.stores.dir(key);
        let sets: Vec<TabSet> = if dir.as_os_str().is_empty() {
            Vec::new()
        } else {
            std::fs::read(dir.join(FILE))
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default()
        };
        self.tab_sets
            .borrow_mut()
            .insert(key.to_owned(), sets.clone());
        sets
    }

    /// Save and then show `sets`; what is shown is always what is on disk.
    fn store_tab_sets(&mut self, key: &str, sets: Vec<TabSet>) -> std::io::Result<()> {
        let dir = self.stores.dir(key);
        if !dir.as_os_str().is_empty() {
            crate::bgwrite::write_now(&dir.join(FILE), &serde_json::to_vec(&sets)?, false)?;
        }
        self.tab_sets.borrow_mut().insert(key.to_owned(), sets);
        let windows: Vec<WindowId> = self.windows.keys().copied().collect();
        self.dirty.extend(windows);
        Ok(())
    }

    /// For the Library: everything saved. For the sidebar: `brief`.
    pub(super) fn tab_sets_json(&self, key: &str, brief: bool) -> Value {
        let sets = self.sets_of(key);
        if brief {
            sets.iter()
                .take(12)
                .map(|s| json!({"id": s.id, "name": s.name, "n": s.tabs.len()}))
                .collect()
        } else {
            json!(sets)
        }
    }

    /// The tabs `tabset_save` would take: a folder's, or this space's
    /// open tabs outside folders. Not dsurf's own pages, not a call.
    fn tabs_to_save(
        &self,
        engine: &WebEngine,
        window: WindowId,
        folder: Option<u32>,
        picked: &[TabId],
    ) -> Vec<(TabId, SavedTab)> {
        let Some(m) = self.windows.get(&window) else {
            return Vec::new();
        };
        let tabs = match folder {
            Some(id) => m
                .workspaces
                .iter()
                .flat_map(|w| &w.folders)
                .find(|f| f.id == id)
                .map(|f| f.tabs.clone())
                .unwrap_or_default(),
            None if !picked.is_empty() => {
                let mut all = m.all_tabs();
                all.retain(|t| picked.contains(t));
                all
            }
            None => m.unpinned(),
        };
        tabs.into_iter()
            .filter(|t| engine.ui_tab_page(*t).is_none() && !engine.is_in_call(*t))
            .filter_map(|t| {
                let s = engine.tab_state(t).ok()?;
                let c = s.current();
                (c.url.starts_with("http://") || c.url.starts_with("https://")).then(|| {
                    (
                        t,
                        SavedTab {
                            url: c.url.clone(),
                            title: c.title.clone(),
                        },
                    )
                })
            })
            .take(MAX_TABS)
            .collect()
    }

    pub(super) fn run_tab_sets(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        cmd: &str,
        v: &Value,
    ) -> Option<bool> {
        if !cmd.starts_with("tabset_") {
            return None;
        }
        let key = self.win_profile(window);
        let sets = self.sets_of(&key);
        let id = v.get("id").and_then(Value::as_u64).unwrap_or(0);
        let text = v.get("text").and_then(Value::as_str).unwrap_or("").trim();
        let failed = |b: &Self, engine: &WebEngine, e: &std::io::Error| {
            b.toast(
                engine,
                window,
                &format!("Saved tabs not changed: {}", crate::bgwrite::reason(e)),
            );
        };
        Some(match cmd {
            "tabset_save" => {
                if self.private_windows.contains(&window) {
                    self.toast(engine, window, "Tabs of a private window are not saved");
                    return Some(false);
                }
                let folder = v
                    .get("folder")
                    .and_then(Value::as_u64)
                    .and_then(|f| u32::try_from(f).ok());
                let found = self.tabs_to_save(engine, window, folder, &multi::tab_list(v));
                if found.is_empty() {
                    self.toast(engine, window, "There are no open pages to save here");
                    return Some(false);
                }
                let name: String = if text.is_empty() { "Saved tabs" } else { text }
                    .chars()
                    .take(60)
                    .collect();
                let (tabs, saved): (Vec<TabId>, Vec<SavedTab>) = found.into_iter().unzip();
                let n = tabs.len();
                let mut next = sets;
                if next.len() >= MAX_SETS && !next.iter().any(|s| s.name == name) {
                    self.toast(engine, window, "Too many saved sets: delete one first");
                    return Some(false);
                }
                let id = put(&mut next, &name, saved, now_secs());
                // The tabs close only once they are safe on disk.
                if let Err(e) = self.store_tab_sets(&key, next) {
                    self.toast(
                        engine,
                        window,
                        &format!(
                            "Tabs not saved, so none was closed: {}",
                            crate::bgwrite::reason(&e)
                        ),
                    );
                    return Some(false);
                }
                self.close_many(engine, window, &tabs);
                if let Some(f) = folder
                    && let Some(m) = self.windows.get_mut(&window)
                    && m.workspaces
                        .iter()
                        .flat_map(|w| &w.folders)
                        .any(|x| x.id == f && x.tabs.is_empty() && x.feed.is_none())
                {
                    m.remove_folder(f);
                }
                let what = if n == 1 { "tab" } else { "tabs" };
                let t = Value::String(format!("Saved {n} {what} as “{name}”"));
                let a = json!({"label": "Open again", "cmd": "tabset_open", "args": {"id": id}});
                engine.ui_execute(window, &format!("window.dsurf && dsurf.toast({t}, {a})"));
                self.push_library(engine, window, "");
                true
            }
            "tabset_open" => {
                let Some(set) = sets.into_iter().find(|s| s.id == id) else {
                    return Some(false);
                };
                let mut opened = Vec::new();
                for t in &set.tabs {
                    if let Some(tab) = self.open_tab(engine, window, &t.url, true) {
                        opened.push(tab);
                    }
                }
                let Some(first) = opened.first().copied() else {
                    self.toast(engine, window, "These tabs could not be opened");
                    return Some(false);
                };
                if opened.len() > 1
                    && let Some(m) = self.windows.get_mut(&window)
                {
                    m.add_folder(&set.name, &opened);
                }
                if let Some(m) = self.windows.get_mut(&window) {
                    m.activate(first);
                }
                self.apply(engine, window);
                engine.focus_tab(first);
                self.dirty.insert(window);
                true
            }
            "tabset_rename" => {
                let mut next = sets;
                if let Some(s) = next.iter_mut().find(|s| s.id == id)
                    && !text.is_empty()
                {
                    s.name = text.chars().take(60).collect();
                    if let Err(e) = self.store_tab_sets(&key, next) {
                        failed(self, engine, &e);
                    }
                    self.push_library(engine, window, "");
                }
                false
            }
            "tabset_delete" => {
                let mut next = sets;
                let Some(i) = next.iter().position(|s| s.id == id) else {
                    return Some(false);
                };
                let gone = next.remove(i);
                match self.store_tab_sets(&key, next) {
                    Ok(()) => {
                        self.toast_action(
                            engine,
                            window,
                            &format!("Removed “{}”", gone.name),
                            "Undo",
                            "tabset_undo",
                        );
                        self.tab_set_gone = Some((key, gone));
                    }
                    Err(e) => failed(self, engine, &e),
                }
                self.push_library(engine, window, "");
                false
            }
            "tabset_undo" => {
                if let Some((key, set)) = self.tab_set_gone.take() {
                    let mut next = self.sets_of(&key);
                    next.push(set);
                    next.sort_by_key(|s| std::cmp::Reverse(s.at));
                    if let Err(e) = self.store_tab_sets(&key, next) {
                        failed(self, engine, &e);
                    }
                    self.push_library(engine, window, "");
                }
                false
            }
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_used_again_replaces_its_set() {
        let tab = |u: &str| SavedTab {
            url: u.into(),
            title: String::new(),
        };
        let mut sets = Vec::new();
        let a = put(&mut sets, "Trip", vec![tab("https://a.test")], 1);
        let b = put(&mut sets, "Work", vec![tab("https://b.test")], 2);
        assert_ne!(a, b);
        assert_eq!(put(&mut sets, "trip", vec![tab("https://c.test")], 3), a);
        assert_eq!(sets.len(), 2);
        assert_eq!(sets[0].tabs[0].url, "https://c.test");
        sets[0].tabs[0].title = "Lisbon trams".into();
        let hits = |q: &str| find(&sets, q, 9);
        assert_eq!(hits("TRIP")[0]["n"], 1);
        assert_eq!(hits("lisbon c.test")[0]["url"], "https://c.test");
        assert!(hits("").is_empty() && hits("nothing").is_empty());
        let text = serde_json::to_string(&sets).unwrap();
        assert_eq!(serde_json::from_str::<Vec<TabSet>>(&text).unwrap(), sets);
    }
}
