//! Commands for windows, split view, spaces and the sidebar's place.

use super::*;

impl Browser {
    /// `None` = not one of these commands.
    pub(super) fn run_window(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        cmd: &str,
        v: &Value,
        tab: Option<TabId>,
    ) -> Option<bool> {
        let text = v.get("text").and_then(Value::as_str).unwrap_or("");
        fn model(b: &mut Browser, window: WindowId) -> &mut Model {
            b.windows.get_mut(&window).expect("checked")
        }
        Some(match cmd {
            "toggle_narrow" => {
                let on = !crate::prefs::with(|p| p.sidebar_narrow);
                crate::prefs::update(|p| p.sidebar_narrow = on);
                self.apply_prefs(engine, &["sidebar_narrow".to_owned()]);
                true
            }
            "new_window" => {
                self.new_window(engine, crate::DEFAULT_URL);
                true
            }
            "little_window" => {
                // A link (or the current page with "page": true) in a little
                // window; otherwise an empty one with the address bar open.
                let url = v["url"].as_str().map(str::to_owned).or_else(|| {
                    v["page"]
                        .as_bool()
                        .filter(|p| *p)
                        .and(tab)
                        .and_then(|t| engine.tab_state(t).ok())
                        .map(|s| s.current().url.clone())
                });
                let empty = url.is_none();
                if let Some(w) =
                    self.open_little(engine, url.as_deref().unwrap_or(crate::DEFAULT_URL))
                    && empty
                {
                    self.focus_address(engine, w, false);
                }
                false
            }
            "little_expand" => {
                if self.little.contains(&window) {
                    self.expand_little(engine, window);
                } else if let Some(t) = tab
                    && let Ok(s) = engine.tab_state(t)
                {
                    // From a normal window: pop the page out into a little one.
                    let url = s.current().url.clone();
                    self.close_tab(engine, t);
                    self.open_little(engine, &url);
                }
                true
            }
            // A sidebar menu closed with Esc: the keyboard goes back to the page.
            "swap_split" => {
                model(self, window).swap_split();
                self.apply(engine, window);
                true
            }
            "move_tab" => {
                if let (Some(tab), Some(i)) = (tab, v.get("index").and_then(Value::as_u64)) {
                    model(self, window).move_tab(tab, usize::try_from(i).unwrap_or(0));
                    self.apply(engine, window);
                    self.dirty.insert(window);
                }
                true
            }
            "move_to_workspace" => {
                if let (Some(tab), Some(ws)) = (tab, v.get("workspace").and_then(Value::as_u64)) {
                    let ws = u32::try_from(ws).unwrap_or(0);
                    let m = model(self, window);
                    let from = m
                        .workspaces
                        .iter()
                        .find(|w| {
                            w.pinned.contains(&tab)
                                || w.tabs.contains(&tab)
                                || w.folders.iter().any(|f| f.tabs.contains(&tab))
                        })
                        .map(|w| w.profile.clone());
                    let to = m
                        .workspaces
                        .iter()
                        .find(|w| w.id == ws)
                        .map(|w| w.profile.clone());
                    m.move_to_workspace(tab, ws);
                    // Another space, another profile: reopen it in that jar.
                    if let (Some(from), Some(to)) = (from, to)
                        && from != to
                    {
                        let p = self.profile_named(engine, &to);
                        self.reprofile_tab(engine, window, tab, p);
                    }
                    self.apply(engine, window);
                }
                true
            }
            "split" => {
                let tabs: Vec<TabId> = v
                    .get("tabs")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_u64)
                    .map(TabId)
                    .collect();
                if model(self, window).split(&tabs) {
                    self.apply(engine, window);
                }
                true
            }
            "toggle_split" => {
                if model(self, window).split.is_empty() {
                    // The other side asks which tab to show ("pick a tab").
                    self.open_split_picker(engine, window);
                } else {
                    model(self, window).unsplit();
                    self.drop_split_picker(engine, window);
                }
                self.apply(engine, window);
                true
            }
            "unsplit" => {
                model(self, window).unsplit();
                self.drop_split_picker(engine, window);
                self.apply(engine, window);
                true
            }
            // The split picker: a tab, or an address / search, for its side.
            "new_workspace" => {
                let name = if text.is_empty() { "Space" } else { text };
                let n = model(self, window).workspaces.len();
                let first = space_icon_for(name, n);
                let icon = v
                    .get("icon")
                    .and_then(Value::as_str)
                    .and_then(crate::prefs::icon_value)
                    .unwrap_or(first);
                let id = model(self, window).add_workspace(name, &icon);
                model(self, window).switch_workspace(id);
                self.apply(engine, window);
                true
            }
            "switch_workspace" => {
                if let Some(id) = v.get("workspace").and_then(Value::as_u64) {
                    model(self, window).switch_workspace(u32::try_from(id).unwrap_or(0));
                    self.apply(engine, window);
                }
                true
            }
            // Alt+1…Alt+0: the space at that place in the switcher.
            c if c.starts_with("workspace_") => {
                let n = c["workspace_".len()..].parse::<usize>().unwrap_or(0);
                let m = model(self, window);
                if let Some(id) = n
                    .checked_sub(1)
                    .and_then(|i| m.workspaces.get(i))
                    .map(|w| w.id)
                {
                    m.switch_workspace(id);
                    self.apply(engine, window);
                }
                true
            }
            "next_workspace" | "prev_workspace" => {
                model(self, window).cycle_workspace(cmd == "next_workspace");
                self.apply(engine, window);
                true
            }
            "rename_workspace" => {
                if let Some(id) = v.get("workspace").and_then(Value::as_u64) {
                    let icon = v.get("icon").and_then(Value::as_str);
                    model(self, window).rename_workspace(
                        u32::try_from(id).unwrap_or(0),
                        text,
                        icon,
                    );
                    self.dirty.insert(window);
                }
                true
            }
            "delete_workspace" => {
                if let Some(id) = v.get("workspace").and_then(Value::as_u64) {
                    let tabs = model(self, window).remove_workspace(u32::try_from(id).unwrap_or(0));
                    for t in tabs {
                        self.meta.remove(&t);
                        let _ = engine.close_tab(t);
                    }
                    self.apply(engine, window);
                }
                true
            }
            "toggle_compact" => {
                let m = model(self, window);
                m.compact = !m.compact;
                let compact = m.compact;
                self.peeking.remove(&window);
                engine.animate_sidebar_width(
                    window,
                    if compact { EDGE_WIDTH } else { sidebar_width() },
                );
                self.apply(engine, window);
                true
            }
            "split_drag" => {
                let n = |k: &str| v.get(k).and_then(Value::as_f64).map(|f| f.round() as i32);
                if let (Some(i), Some(x), Some(y)) = (
                    v.get("i")
                        .and_then(Value::as_u64)
                        .and_then(|i| usize::try_from(i).ok()),
                    n("x"),
                    n("y"),
                ) {
                    engine.split_drag(window, i, x, y);
                }
                false
            }
            "split_ready" => {
                engine.place_splitters(window);
                false
            }
            "split_reset" => {
                engine.split_reset(window);
                false
            }
            "drop_tab_at" => {
                // The sidebar saw its tab dropped outside itself: if that
                // point is over a page, split with it. (Pages see the drop
                // too, but not on every platform.)
                let at = |k: &str| v.get(k).and_then(Value::as_f64).map(|f| f.round() as i32);
                let dragged = v.get("tab").and_then(Value::as_u64).map(TabId);
                if let (Some(dragged), Some(x), Some(y)) = (dragged, at("x"), at("y")) {
                    if let Some(onto) = engine.tab_at_screen(window, x, y) {
                        self.drop_tab_on(engine, onto, dragged);
                    } else if engine.outside_window(window, x, y) {
                        // Dragged out of dsurf: the page opens in a window of
                        // its own there (not for private tabs: that window
                        // would not be private).
                        self.tab_to_new_window(engine, window, dragged, Some((x, y)));
                    }
                }
                false
            }
            "set_workspace_icon" => {
                if let Some(id) = v
                    .get("workspace")
                    .and_then(Value::as_u64)
                    .and_then(|i| u32::try_from(i).ok())
                    && let Some(icon) = crate::prefs::icon_value(text)
                {
                    let m = model(self, window);
                    if let Some(w) = m.workspaces.iter_mut().find(|w| w.id == id) {
                        w.icon = icon;
                    }
                    self.dirty.insert(window);
                }
                true
            }
            "split_layout_grid" => {
                // Up to four tabs from the active one onwards, in sidebar order.
                let m = model(self, window);
                let order: Vec<TabId> = m.workspace().ordered().collect();
                let start = m
                    .active()
                    .and_then(|a| order.iter().position(|t| *t == a))
                    .unwrap_or(0);
                let mut pick: Vec<TabId> = order.iter().copied().skip(start).take(4).collect();
                if pick.len() < 4 {
                    for t in order.iter().copied().take(start).rev() {
                        if pick.len() == 4 {
                            break;
                        }
                        pick.insert(0, t);
                    }
                }
                if pick.len() < 3 {
                    self.toast(
                        engine,
                        window,
                        "A grid needs at least 3 tabs in this workspace",
                    );
                    return Some(false);
                }
                m.split_layout = dsurf_tabs::model::SplitLayout::Grid;
                m.split(&pick);
                self.apply(engine, window);
                true
            }
            "split_layout_vertical" | "split_layout_horizontal" => {
                let m = model(self, window);
                m.split_layout = if cmd == "split_layout_vertical" {
                    dsurf_tabs::model::SplitLayout::Vertical
                } else {
                    dsurf_tabs::model::SplitLayout::Horizontal
                };
                if m.split.is_empty() {
                    let order: Vec<TabId> = m.workspace().ordered().collect();
                    if let Some(a) = m.active()
                        && let Some(i) = order.iter().position(|t| *t == a)
                        && let Some(&o) = order
                            .get(i + 1)
                            .or_else(|| i.checked_sub(1).and_then(|j| order.get(j)))
                    {
                        m.split(&[a, o]);
                    }
                }
                self.apply(engine, window);
                true
            }
            "toggle_sidebar_side" => {
                let m = model(self, window);
                m.sidebar_right = !m.sidebar_right;
                self.apply(engine, window);
                true
            }
            "window_minimize" => {
                engine.window_minimize(window);
                false
            }
            "window_maximize" => {
                engine.window_toggle_maximize(window);
                false
            }
            "window_close" => {
                if !self.call_holds_window(engine, window) {
                    self.close_window_clearing(engine, window);
                }
                false
            }
            "window_close_sure" => {
                self.close_window_clearing(engine, window);
                false
            }
            "window_close_now" => {
                if self.windows.contains_key(&window) {
                    engine.window_close_anyway(window);
                }
                false
            }
            _ => return None,
        })
    }
}
