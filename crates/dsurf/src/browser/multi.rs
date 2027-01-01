//! Commands for several tabs picked in the sidebar (`tabs`: their ids), and
//! opening a list of links.

use super::undo::{Undo, tabs_text};
use super::*;

/// Most links one paste opens.
const MAX_LINKS: usize = 50;
/// Links past this many load when their tab is opened.
const LOAD_NOW: usize = 8;

/// The tab ids in `v.tabs`, each once.
pub(super) fn tab_list(v: &Value) -> Vec<TabId> {
    let mut out: Vec<TabId> = Vec::new();
    for t in v
        .get("tabs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_u64)
        .map(TabId)
    {
        if !out.contains(&t) {
            out.push(t);
        }
    }
    out
}

/// The web addresses in `v.urls`, each once, capped.
fn link_list(v: &Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for u in v
        .get("urls")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::trim)
    {
        if out.len() < MAX_LINKS
            && dsurf_import::is_allowed_str(u)
            && !out.iter().any(|x| x.as_str() == u)
        {
            out.push(u.to_owned());
        }
    }
    out
}

impl Browser {
    /// Commands on several tabs; `None` = not one of them.
    pub(super) fn run_multi(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        cmd: &str,
        v: &Value,
    ) -> Option<bool> {
        if cmd == "open_links" {
            return Some(self.open_links(engine, window, v));
        }
        if !cmd.starts_with("tabs_") {
            return None;
        }
        // In sidebar order, whatever order they were picked in.
        let asked = tab_list(v);
        let m = self.windows.get(&window)?;
        let mut tabs = m.all_tabs();
        tabs.retain(|t| asked.contains(t));
        let active = m.active();
        let on = v.get("on").and_then(Value::as_bool).unwrap_or(true);
        let id = |k: &str| {
            v.get(k)
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok())
        };
        // (A command of this name that is not ours, such as `tabs_page`,
        // goes on to the others.)
        match cmd {
            "tabs_close" | "tabs_move" | "tabs_folder" | "tabs_order" | "tabs_pin"
            | "tabs_mute" | "tabs_copy" | "tabs_reload" | "tabs_sleep" => {}
            _ => return None,
        }
        if tabs.is_empty() {
            return Some(false);
        }
        Some(match cmd {
            "tabs_close" => {
                // Pinned tabs stay, as with their own close button.
                let stay = crate::prefs::with(|p| p.pinned_close != "close");
                let m = self.windows.get(&window)?;
                let (kept, going): (Vec<TabId>, Vec<TabId>) = tabs
                    .into_iter()
                    .partition(|t| stay && m.pinned_urls.contains_key(t));
                let calls = going.iter().filter(|t| engine.is_in_call(**t)).count();
                let note = match (kept.len(), calls) {
                    (0, 0) => "",
                    (_, 0) => ". Pinned tabs stayed",
                    (0, _) => ". The tab in a call stayed",
                    _ => ". Pinned tabs and the one in a call stayed",
                };
                let n = self.close_with_undo(engine, window, &going, |n| {
                    format!("Closed {}{note}", tabs_text(n))
                });
                if n == 0 {
                    self.toast(engine, window, &format!("No tab closed{note}"));
                }
                n > 0
            }
            "tabs_move" => {
                let space = id("workspace")?;
                // The one in front last, so no other tab wakes up meanwhile.
                let (front, mut list): (Vec<TabId>, Vec<TabId>) =
                    tabs.into_iter().partition(|t| Some(*t) == active);
                list.extend(front);
                for t in list {
                    self.run(
                        engine,
                        window,
                        "move_to_workspace",
                        &json!({"cmd": "move_to_workspace", "tab": t.0, "workspace": space}),
                    );
                }
                true
            }
            "tabs_folder" => {
                let name = v.get("text").and_then(Value::as_str).unwrap_or("").trim();
                let name = if name.is_empty() { "Folder" } else { name };
                let m = self.windows.get_mut(&window)?;
                let done = m.gather(&tabs, id("folder"), name).is_some();
                self.dirty.insert(window);
                done
            }
            "tabs_order" => {
                let before = v.get("before").and_then(Value::as_u64).map(TabId);
                self.windows.get_mut(&window)?.move_many(&tabs, before);
                self.dirty.insert(window);
                true
            }
            "tabs_pin" => {
                for t in tabs {
                    let m = self.windows.get_mut(&window)?;
                    let pinned = m
                        .place_of(t)
                        .is_some_and(|p| p.section == dsurf_tabs::model::Section::Pinned);
                    if pinned == on || m.essentials.contains(&t) {
                        continue;
                    }
                    // Out of a folder first: pinning goes from the open tabs.
                    if on && m.workspaces.iter().any(|w| w.is_pinned(t)) {
                        m.toggle_pin(t);
                    }
                    m.toggle_pin(t);
                    if on && let Ok(s) = engine.tab_state(t) {
                        m.set_pinned_url(t, &s.current().url);
                    }
                    self.pin_guard(engine, t);
                }
                self.dirty.insert(window);
                true
            }
            "tabs_mute" => {
                for t in tabs {
                    let _ = engine.set_audio_muted(t, on);
                }
                self.dirty.insert(window);
                false
            }
            "tabs_reload" => {
                for t in tabs {
                    let _ = engine.reload(t, false);
                }
                false
            }
            "tabs_sleep" => {
                let shown = self.windows.get(&window)?.visible();
                let mut n = 0;
                for t in tabs {
                    if !shown.contains(&t)
                        && !engine.is_in_call(t)
                        && engine.set_lifecycle(t, Lifecycle::Discarded).is_ok()
                    {
                        n += 1;
                    }
                }
                self.toast(engine, window, &format!("Put {} to sleep", tabs_text(n)));
                self.dirty.insert(window);
                false
            }
            _ => {
                let lines: Vec<String> = tabs
                    .iter()
                    .filter_map(|t| engine.tab_state(*t).ok())
                    .map(|s| s.current().url.clone())
                    .filter(|u| dsurf_import::is_allowed_str(u))
                    .collect();
                if lines.is_empty() {
                    self.toast(engine, window, "None of these tabs has a web address");
                } else {
                    let what = match lines.len() {
                        1 => "Copied 1 link".to_owned(),
                        n => format!("Copied {n} links"),
                    };
                    self.copy_to_clipboard(engine, window, &lines.join("\n"), &what);
                }
                false
            }
        })
    }

    /// Open the pasted links as tabs of this space, in a folder if asked.
    fn open_links(&mut self, engine: &mut WebEngine, window: WindowId, v: &Value) -> bool {
        let urls = link_list(v);
        let Some(home) = self.windows.get(&window).map(|m| m.workspace().id) else {
            return false;
        };
        // From the Start page of a new tab: the links take its place.
        let start_tab = (v.get("start").and_then(Value::as_bool) == Some(true))
            .then(|| self.windows.get(&window).and_then(Model::active))
            .flatten()
            .filter(|t| engine.ui_tab_page(*t).as_deref() == Some("start.html"));
        let mut opened = Vec::new();
        for (i, u) in urls.iter().enumerate() {
            let Some(t) = self.open_tab(engine, window, u, true) else {
                continue;
            };
            if i >= LOAD_NOW {
                let _ = engine.set_lifecycle(t, Lifecycle::Discarded);
            }
            opened.push(t);
            // A site with a space of its own went there: stay here.
            if let Some(m) = self.windows.get_mut(&window)
                && m.workspace().id != home
            {
                m.switch_workspace(home);
            }
        }
        let Some(first) = opened.first().copied() else {
            self.toast(engine, window, "These links could not be opened");
            return false;
        };
        let m = self.windows.get_mut(&window).expect("window");
        if v.get("folder").and_then(Value::as_bool) == Some(true) {
            let name = v.get("text").and_then(Value::as_str).unwrap_or("").trim();
            m.gather(&opened, None, if name.is_empty() { "Links" } else { name });
        }
        m.activate(first);
        self.apply(engine, window);
        engine.focus_tab(first);
        if let Some(t) = start_tab {
            self.drop_start_tab(engine, window, t);
        }
        self.dirty.insert(window);
        let late = opened.len().saturating_sub(LOAD_NOW);
        let text = if late > 0 {
            format!(
                "Opened {} links. The last {late} load when you open them",
                opened.len()
            )
        } else {
            format!("Opened {} links", opened.len())
        };
        self.toast(engine, window, &text);
        true
    }

    /// The Start page's tab, once what was asked for took its place: gone
    /// without a trace (not a "recently closed" tab).
    pub(super) fn drop_start_tab(&mut self, engine: &mut WebEngine, window: WindowId, tab: TabId) {
        if let Some(m) = self.windows.get_mut(&window) {
            m.remove_tab(tab);
        }
        self.meta.remove(&tab);
        self.page_tabs.remove(&tab);
        let _ = engine.close_tab(tab);
        self.apply(engine, window);
    }

    /// Delete a folder (its tabs become pinned tabs), with Undo.
    pub(super) fn delete_folder(&mut self, engine: &WebEngine, window: WindowId, folder: u32) {
        let Some(taken) = self
            .windows
            .get_mut(&window)
            .and_then(|m| m.take_folder(folder))
        else {
            return;
        };
        self.dirty.insert(window);
        let n = taken.folder.tabs.len();
        let text = if n == 0 {
            format!("Deleted the folder “{}”", taken.folder.name)
        } else {
            format!(
                "Deleted the folder “{}”: {} now pinned",
                taken.folder.name,
                tabs_text(n)
            )
        };
        self.toast_undo(engine, window, &text, Undo::Folder(window, taken));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_links_open_each_once() {
        let v = json!({"urls": ["https://a.test/", " https://a.test/ ", "javascript:alert(1)",
            "file:///etc/passwd", "https://u:p@b.test/", "http://b.test/x", 7]});
        assert_eq!(link_list(&v), ["https://a.test/", "http://b.test/x"]);
        let many: Vec<String> = (0..80).map(|i| format!("https://a.test/{i}")).collect();
        assert_eq!(link_list(&json!({"urls": many})).len(), MAX_LINKS);
        assert!(link_list(&json!({})).is_empty());
        assert_eq!(
            tab_list(&json!({"tabs": [3, 1, 3, "x"]})),
            [TabId(3), TabId(1)]
        );
    }
}
