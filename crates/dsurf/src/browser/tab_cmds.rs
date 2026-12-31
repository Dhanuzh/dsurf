//! Commands that tidy tabs and folders, and the media, downloads,
//! history and shields controls of the sidebar.

use super::*;

impl Browser {
    /// Tab housekeeping and sidebar controls; `None` = not one of them.
    pub(super) fn run_tabs(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        cmd: &str,
        v: &Value,
        tab: Option<TabId>,
    ) -> Option<bool> {
        let text = v.get("text").and_then(Value::as_str).unwrap_or("");
        Some(match cmd {
            "toggle_folder" | "rename_folder" | "delete_folder" => {
                if let Some(f) = v
                    .get("folder")
                    .and_then(Value::as_u64)
                    .and_then(|f| u32::try_from(f).ok())
                {
                    let m = self.windows.get_mut(&window).expect("window");
                    match cmd {
                        "toggle_folder" => m.toggle_folder(f),
                        "rename_folder" => m.rename_folder(f, text),
                        _ => m.remove_folder(f),
                    }
                    self.dirty.insert(window);
                }
                true
            }
            "group_tabs" => {
                // A tab dropped onto another tab: the two become a folder
                // (or the dropped one joins the target's folder).
                let other = v
                    .get("other")
                    .and_then(Value::as_u64)
                    .map(TabId)
                    .filter(|o| self.window_of(*o) == Some(window));
                if let (Some(t), Some(o)) = (tab, other) {
                    let site = |x: TabId| {
                        engine
                            .tab_state(x)
                            .ok()
                            .and_then(|s| omnibox::host_of(&s.current().url).map(str::to_owned))
                            .map(|h| h.trim_start_matches("www.").to_owned())
                    };
                    let name = match (site(t), site(o)) {
                        (Some(a), Some(b)) if a == b => a,
                        _ => "Group".to_owned(),
                    };
                    if self
                        .windows
                        .get_mut(&window)
                        .expect("window")
                        .group_tabs(t, o, &name)
                        .is_some()
                    {
                        self.dirty.insert(window);
                    }
                }
                true
            }
            "move_to_folder" => {
                if let (Some(t), Some(f)) = (
                    tab,
                    v.get("folder")
                        .and_then(Value::as_u64)
                        .and_then(|f| u32::try_from(f).ok()),
                ) {
                    self.windows
                        .get_mut(&window)
                        .expect("window")
                        .move_to_folder(t, f);
                    self.dirty.insert(window);
                }
                true
            }
            "cycle_workspace_theme" => {
                let m = self.windows.get_mut(&window).expect("window");
                let ws = m.current;
                let cur = THEMES
                    .iter()
                    .position(|c| *c == m.workspaces[ws].color)
                    .unwrap_or(0);
                THEMES[(cur + 1) % THEMES.len()].clone_into(&mut m.workspaces[ws].color);
                self.dirty.insert(window);
                true
            }
            "close_unpinned" => {
                // A tab in a call stays: it closes only when asked by itself.
                for t in self.windows.get_mut(&window).expect("window").unpinned() {
                    if !engine.is_in_call(t) {
                        self.close_tab(engine, t);
                    }
                }
                true
            }
            // Sort this space's tabs (not pinned ones, not folders): by
            // name, by site, most recently used, or the order they opened.
            "sort_tabs" | "sort_tabs_name" | "sort_tabs_site" | "sort_tabs_recent" => {
                let by = v
                    .get("by")
                    .and_then(Value::as_str)
                    .or_else(|| cmd.strip_prefix("sort_tabs_"))
                    .unwrap_or("name")
                    .to_owned();
                let tabs = self.windows.get_mut(&window).expect("window").loose_tabs();
                let mut keyed: Vec<(String, u64, TabId)> = tabs
                    .iter()
                    .map(|t| {
                        let (url, title) = engine
                            .tab_state(*t)
                            .map(|s| (s.current().url.clone(), s.current().title.clone()))
                            .unwrap_or_default();
                        let site = omnibox::host_of(&url)
                            .unwrap_or("")
                            .trim_start_matches("www.")
                            .to_lowercase();
                        let seen = self.meta.get(t).map_or(0, |m| m.last_seen);
                        let key = match by.as_str() {
                            "site" => format!("{site}\u{1}{}", title.to_lowercase()),
                            _ => title.to_lowercase(),
                        };
                        (key, seen, *t)
                    })
                    .collect();
                match by.as_str() {
                    "recent" => keyed.sort_by_key(|k| std::cmp::Reverse(k.1)),
                    "opened" => keyed.sort_by_key(|k| k.2.0),
                    _ => keyed.sort_by(|a, b| a.0.cmp(&b.0)),
                }
                let order: Vec<TabId> = keyed.into_iter().map(|k| k.2).collect();
                self.windows
                    .get_mut(&window)
                    .expect("window")
                    .set_loose_order(&order);
                true
            }
            "tidy_up" => {
                // Unpinned tabs in this space nobody looked at for half an
                // hour go away (reopen them from History or Ctrl+Shift+T).
                let cutoff = now_secs().saturating_sub(30 * 60);
                let m = self.windows.get_mut(&window).expect("window");
                let visible = m.visible();
                let stale: Vec<TabId> = m
                    .unpinned()
                    .into_iter()
                    .filter(|t| !visible.contains(t) && !self.playing.contains(t))
                    .filter(|t| !engine.is_in_call(*t))
                    .filter(|t| {
                        self.meta
                            .get(t)
                            .is_some_and(|x| x.last_seen > 0 && x.last_seen < cutoff)
                    })
                    .collect();
                for t in &stale {
                    self.close_tab(engine, *t);
                }
                let msg = match stale.len() {
                    0 => "Nothing to tidy: every tab was used in the last 30 minutes".to_owned(),
                    1 => "Tidied 1 tab (Ctrl+Shift+T brings it back)".to_owned(),
                    n => format!("Tidied {n} tabs untouched for 30 minutes"),
                };
                self.toast(engine, window, &msg);
                true
            }
            "mute_others" => {
                // Every tab but this one (or the one in front) goes quiet.
                let keep = tab.or_else(|| self.windows.get(&window).and_then(Model::active));
                let mut n = 0;
                let all: Vec<TabId> = self.windows.values().flat_map(Model::all_tabs).collect();
                for t in all {
                    // The engine's own flag too: calls and games often play
                    // sound with no media element.
                    let sound = self.playing.contains(&t) || engine.is_audible(t);
                    if Some(t) != keep && !engine.is_audio_muted(t) && sound {
                        let _ = engine.set_audio_muted(t, true);
                        n += 1;
                    }
                }
                let msg = match n {
                    0 => "No other tab is playing sound".to_owned(),
                    1 => "Muted 1 tab".to_owned(),
                    n => format!("Muted {n} tabs"),
                };
                self.toast(engine, window, &msg);
                self.dirty
                    .extend(self.windows.keys().copied().collect::<Vec<_>>());
                true
            }
            "group_site" => {
                // This tab and the other loose tabs of its site go into a
                // folder named after the site.
                let Some(t) = tab else { return Some(false) };
                let host_of = |x: TabId| {
                    engine
                        .tab_state(x)
                        .ok()
                        .and_then(|s| omnibox::host_of(&s.current().url).map(str::to_owned))
                        .map(|h| h.trim_start_matches("www.").to_owned())
                };
                let Some(host) = host_of(t) else {
                    self.toast(engine, window, "This tab has no site to group by");
                    return Some(false);
                };
                let m = self.windows.get_mut(&window).expect("window");
                let same: Vec<TabId> = m
                    .unpinned()
                    .into_iter()
                    .filter(|x| host_of(*x).as_deref() == Some(host.as_str()))
                    .collect();
                if same.len() < 2 {
                    self.toast(engine, window, &format!("No other {host} tabs to group"));
                    return Some(false);
                }
                let n = same.len();
                self.windows
                    .get_mut(&window)
                    .expect("window")
                    .add_folder(&host, &same);
                self.toast(engine, window, &format!("Grouped {n} {host} tabs"));
                self.dirty.insert(window);
                true
            }
            "close_duplicates" => {
                let m = self.windows.get_mut(&window).expect("window");
                let visible = m.visible();
                let active = m.active();
                let mut seen: HashMap<String, TabId> = HashMap::new();
                let mut dupes = Vec::new();
                let mut tabs = m.unpinned();
                // Keep the tab in view when it has twins.
                tabs.sort_by_key(|t| !(Some(*t) == active || visible.contains(t)));
                for t in tabs {
                    let Ok(st) = engine.tab_state(t) else {
                        continue;
                    };
                    let url = st.current().url.clone();
                    let key = url
                        .split('#')
                        .next()
                        .unwrap_or(&url)
                        .trim_end_matches('/')
                        .to_owned();
                    if key.is_empty() || key == "about:blank" {
                        continue;
                    }
                    if seen.insert(key, t).is_some() && !engine.is_in_call(t) {
                        dupes.push(t);
                    }
                }
                for t in &dupes {
                    self.close_tab(engine, *t);
                }
                let msg = match dupes.len() {
                    0 => "No duplicate tabs".to_owned(),
                    1 => "Closed 1 duplicate tab".to_owned(),
                    n => format!("Closed {n} duplicate tabs"),
                };
                self.toast(engine, window, &msg);
                true
            }
            "copy_text" => {
                let text = v["text"].as_str().unwrap_or_default();
                if !text.is_empty() {
                    self.copy_to_clipboard(engine, window, text, "Copied");
                }
                false
            }
            "unload_workspace" | "unload_other_workspaces" => {
                let m = self.windows.get_mut(&window).expect("window");
                let visible = m.visible();
                let targets: Vec<TabId> = if cmd == "unload_workspace" {
                    m.workspace().ordered().collect()
                } else {
                    m.workspaces
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| *i != m.current)
                        .flat_map(|(_, w)| w.ordered().collect::<Vec<_>>())
                        .collect()
                };
                let mut n = 0;
                for t in targets.into_iter().filter(|t| !visible.contains(t)) {
                    if engine.set_lifecycle(t, Lifecycle::Discarded).is_ok() {
                        n += 1;
                    }
                }
                self.toast(engine, window, &format!("Put {n} tabs to sleep"));
                self.dirty.insert(window);
                false
            }
            "media_toggle" | "media_mute" | "media_focus" | "media_seek" => {
                if let Some(t) = tab {
                    match cmd {
                        "media_toggle" => {
                            let js = "(() => { const m = [...document.querySelectorAll('audio,video')]; \
                                    const playing = m.filter(x => !x.paused); \
                                    if (playing.length) playing.forEach(x => x.pause()); else m.forEach(x => x.play()); \
                                    return playing.length > 0; })()";
                            if let Ok(call) = engine.devtools_call(
                                t,
                                "Runtime.evaluate",
                                json!({"expression": js, "userGesture": true}),
                            ) {
                                // A paused tab drops off the card after this probe.
                                self.media_calls.remove(&call);
                            }
                            if self.playing.contains(&t) {
                                self.playing.remove(&t);
                            } else {
                                self.playing.insert(t);
                            }
                        }
                        "media_seek" => {
                            let by = v
                                .get("by")
                                .and_then(Value::as_f64)
                                .unwrap_or(0.0)
                                .clamp(-600.0, 600.0);
                            let js = format!(
                                "(() => {{ const m = [...document.querySelectorAll('audio,video')].find(x => !x.paused) || document.querySelector('audio,video'); \
                                     if (m) m.currentTime = Math.max(0, m.currentTime + ({by})); }})()"
                            );
                            let _ = engine.devtools_call(
                                t,
                                "Runtime.evaluate",
                                json!({"expression": js}),
                            );
                        }
                        "media_mute" => {
                            let muted = engine.is_audio_muted(t);
                            let _ = engine.set_audio_muted(t, !muted);
                        }
                        _ => {
                            if self.windows.get_mut(&window).expect("window").activate(t) {
                                self.apply(engine, window);
                                engine.focus_tab(t);
                            }
                        }
                    }
                    self.dirty.insert(window);
                }
                false
            }
            "download_pause" | "download_resume" => {
                let pause = cmd == "download_pause";
                if let Some(id) = v
                    .get("id")
                    .and_then(Value::as_u64)
                    .and_then(|i| u32::try_from(i).ok())
                    && engine.pause_download(id, pause)
                    && let Some(d) = self.downloads.iter_mut().find(|d| d.id == id)
                {
                    d.paused = pause;
                    let all: Vec<WindowId> = self.windows.keys().copied().collect();
                    self.dirty.extend(all);
                }
                true
            }
            "download_cancel" | "download_show" | "downloads_clear" | "download_open"
            | "download_remove" | "download_retry" => {
                let id = v
                    .get("id")
                    .and_then(Value::as_u64)
                    .and_then(|i| u32::try_from(i).ok());
                match cmd {
                    "download_cancel" => {
                        if let Some(id) = id {
                            engine.cancel_download(id);
                        }
                    }
                    "download_show" => {
                        if let Some(d) =
                            id.and_then(|id| self.downloads.iter().find(|d| d.id == id))
                        {
                            show_in_folder(&d.path);
                        }
                    }
                    "download_open" => {
                        if let Some(d) =
                            id.and_then(|id| self.downloads.iter().find(|d| d.id == id))
                        {
                            open_file(&d.path);
                        }
                    }
                    "download_remove" => {
                        self.downloads
                            .retain(|d| Some(d.id) != id || d.state == "in_progress");
                        self.save_downloads();
                    }
                    "download_retry" => {
                        let url = id
                            .and_then(|id| self.downloads.iter().find(|d| d.id == id))
                            .map(|d| d.url.clone())
                            .unwrap_or_default();
                        let via = self.windows.get(&window).and_then(|m| {
                            m.active()
                                .filter(|t| engine.ui_tab_page(*t).is_none())
                                .or_else(|| {
                                    m.all_tabs()
                                        .into_iter()
                                        .find(|t| engine.ui_tab_page(*t).is_none())
                                })
                        });
                        if url.starts_with("http")
                            && let Some(t) = via
                        {
                            self.downloads.retain(|d| Some(d.id) != id);
                            let _ = engine.start_download(t, &url);
                        }
                    }
                    _ => {
                        self.downloads.retain(|d| d.state == "in_progress");
                        self.save_downloads();
                    }
                }
                self.dirty.insert(window);
                false
            }
            "route_site" | "unroute_site" => {
                let host = tab.and_then(|t| engine.tab_state(t).ok()).and_then(|s| {
                    omnibox::host_of(&s.current().url)
                        .map(|h| h.trim_start_matches("www.").to_ascii_lowercase())
                });
                if let Some(host) = host {
                    self.routes.retain(|(site, _)| *site != host);
                    if cmd == "route_site" {
                        let ws = self
                            .windows
                            .get_mut(&window)
                            .expect("window")
                            .workspace()
                            .name
                            .clone();
                        self.toast(engine, window, &format!("{host} will open in {ws}"));
                        self.routes.push((host, ws));
                    } else {
                        self.toast(engine, window, &format!("{host} opens anywhere again"));
                    }
                    self.save_routes();
                    self.dirty.insert(window);
                }
                false
            }
            // Settings › Spaces: a rule typed in.
            "route_add" => {
                let host = crate::prefs::site_host(&vs(v, "site"));
                let ws = vs(v, "space");
                let known = self
                    .windows
                    .values()
                    .any(|m| m.workspaces.iter().any(|s| s.name == ws));
                if host.is_empty() || host.contains(char::is_whitespace) || !known {
                    self.toast(engine, window, "Type a site, like jira.example.com");
                    return Some(false);
                }
                self.routes.retain(|(site, _)| *site != host);
                self.toast(engine, window, &format!("{host} will open in {ws}"));
                self.routes.push((host, ws));
                self.save_routes();
                self.refresh_settings(engine);
                self.dirty.insert(window);
                false
            }
            "history_search" | "history_recent" => {
                let q = Value::String(text.to_owned());
                let key = self.win_profile(window);
                // Saved tabs and page notes show even with history
                // suggestions off ("saved_only").
                let saved = if text.trim().chars().count() < 2 {
                    json!({})
                } else {
                    json!({"sets": self.tab_sets_search(&key, text), "notes": self.page_notes_search(&key, text)})
                };
                if v.get("saved_only").and_then(Value::as_bool) == Some(true) {
                    engine.float_execute(
                        window,
                        &format!("window.dsurf && dsurf.historyResults({q}, [], [], [], {saved})"),
                    );
                    return Some(false);
                }
                let store = self.stores.get(&key);
                let mut hits = if cmd == "history_recent" || text.trim().is_empty() {
                    store.history.recent(30)
                } else {
                    store.history.search(text, now_secs(), 8)
                };
                if cmd == "history_search" {
                    with_page_text(store, text, &mut hits, 12);
                }
                let marks = if text.trim().is_empty() {
                    Vec::new()
                } else {
                    store.bookmarks.search(text, 5)
                };
                // Open tabs found by the text on their page.
                let texts = if cmd == "history_search" && text.trim().len() > 1 {
                    store.page_text.search(text, 40)
                } else {
                    Vec::new()
                };
                let list = serde_json::to_value(&hits).unwrap_or(Value::Null);
                let marks = serde_json::to_value(&marks).unwrap_or(Value::Null);
                let texts = serde_json::to_value(&texts).unwrap_or(Value::Null);
                engine.float_execute(
                    window,
                    &format!("window.dsurf && dsurf.historyResults({q}, {list}, {marks}, {texts}, {saved})"),
                );
                if cmd == "history_search" {
                    self.web_suggest(window, text, true);
                }
                false
            }
            "show_history" => {
                self.open_float(engine, window, "command");
                engine.float_execute(
                    window,
                    "window.dsurf && dsurf.showHistory && dsurf.showHistory()",
                );
                false
            }
            "welcome_dismiss" => {
                if let Some(f) = self.welcome_flag.take() {
                    if let Some(d) = f.parent() {
                        let _ = std::fs::create_dir_all(d);
                    }
                    let _ = std::fs::write(f, b"1");
                }
                for w in self.windows.keys() {
                    self.dirty.insert(*w);
                }
                false
            }
            "history_clear" => {
                let key = self.win_profile(window);
                let store = self.stores.get(&key);
                store.history.clear();
                store.history_dirty += 1;
                store.page_text.clear();
                store.page_text_dirty += 1;
                self.save_history();
                self.toast(engine, window, "History cleared");
                false
            }
            "ubo_chunk" => {
                if let Some(err) = v.get("error").and_then(Value::as_str) {
                    log(&format!(
                        "dsurf shields: uBO scriptlet conversion failed: {err}"
                    ));
                    return Some(false);
                }
                let i = v.get("i").and_then(Value::as_u64).unwrap_or(0) as usize;
                let n = v.get("n").and_then(Value::as_u64).unwrap_or(0) as usize;
                if i == 0 {
                    self.ubo_chunks.clear();
                }
                if i == self.ubo_chunks.len() {
                    self.ubo_chunks.push(
                        v.get("data")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_owned(),
                    );
                }
                if n > 0 && self.ubo_chunks.len() == n {
                    let json = std::mem::take(&mut self.ubo_chunks).concat();
                    if let Some(sh) = &self.shields {
                        match sh.merge_resources_json(json.as_bytes()) {
                            Ok(total) => {
                                if let Some(dir) = UBO_DIR.get().and_then(|d| d.parent()) {
                                    let _ = std::fs::write(
                                        dir.join(dsurf_shields::updater::UBO_ASSEMBLED_FILE),
                                        &json,
                                    );
                                }
                                let yt = sh
                                    .page_script_for("https://www.youtube.com/watch?v=dQw4w9WgXcQ")
                                    .map_or(0, |s| s.len());
                                log(&format!(
                                    "dsurf shields: {} uBO scriptlets converted ({total} resources); YouTube page scriptlets: {yt} bytes",
                                    v.get("count").and_then(Value::as_u64).unwrap_or(0)
                                ));
                            }
                            Err(e) => log(&format!("dsurf shields: uBO resources rejected: {e}")),
                        }
                    }
                }
                false
            }
            "zap" => {
                if let Some(t) = tab {
                    let _ = engine.devtools_call(
                        t,
                        "Runtime.evaluate",
                        json!({"expression": ZAP_SCRIPT}),
                    );
                    engine.focus_tab(t);
                    self.toast(engine, window, "Click an element to hide it (Esc cancels)");
                }
                false
            }
            "shields_clear_zaps" => {
                let host = tab
                    .and_then(|t| engine.tab_state(t).ok())
                    .and_then(|s| omnibox::host_of(&s.current().url).map(str::to_owned));
                if let (Some(sh), Some(h)) = (&self.shields, host) {
                    sh.clear_user_hides(&h);
                    let _ = sh.save_user_hides(&self.zap_path);
                    if let Some(t) = tab {
                        let _ = engine.reload(t, false);
                    }
                    self.dirty.insert(window);
                }
                false
            }
            _ => return None,
        })
    }
}
