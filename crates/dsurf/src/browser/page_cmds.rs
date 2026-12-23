//! Commands for the page: navigation, find, zoom, Glance, the command bar
//! and the Start page.

use super::*;

impl Browser {
    /// `None` = not one of these commands.
    pub(super) fn run_page(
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
            "navigate" => {
                let Some(url) = omnibox::resolve_input(text, &search_template()) else {
                    return Some(false);
                };
                let new_tab = v.get("new_tab").and_then(Value::as_bool).unwrap_or(false);
                match tab.filter(|_| !new_tab) {
                    Some(tab) => {
                        let _ = engine.navigate(tab, &url);
                        engine.focus_tab(tab);
                    }
                    None => {
                        let twin = self.open_twin(engine, &url);
                        if let Some(tab) = self.open_tab(engine, window, &url, false) {
                            engine.focus_tab(tab);
                            if let Some(old) = twin {
                                self.offer_twin(engine, window, tab, old);
                            }
                        }
                    }
                }
                self.end_peek(engine, window);
                true
            }
            "twin_switch" => {
                // "Already open": back to the first tab, the new one closes.
                let to = v["to"].as_u64().map(TabId);
                if let (Some(new), Some(old)) = (tab, to)
                    && let Some(w) = self.window_of(old)
                {
                    self.close_tab(engine, new);
                    if let Some(m) = self.windows.get_mut(&w) {
                        m.activate(old);
                    }
                    self.apply(engine, w);
                    engine.window_show(w);
                    engine.focus_tab(old);
                    self.dirty.insert(w);
                }
                true
            }
            "drop_link" => {
                let url = vs(v, "url");
                if !(url.starts_with("https://") || url.starts_with("http://")) {
                    return Some(false);
                }
                let folder = v
                    .get("folder")
                    .and_then(Value::as_u64)
                    .and_then(|f| u32::try_from(f).ok());
                if let Some(t) = self.open_tab(engine, window, &url, true)
                    && let Some(f) = folder
                {
                    model(self, window).move_to_folder(t, f);
                }
                let t = Value::String("Opened the link in a new tab".into());
                let a = json!({"label": "Bookmark it", "cmd": "bookmark_url",
                    "args": {"url": url, "title": vs(v, "title")}});
                engine.ui_execute(window, &format!("window.dsurf && dsurf.toast({t}, {a})"));
                true
            }
            // An image dragged onto the sidebar: saved to Downloads.
            "drop_image" => {
                let url = vs(v, "url");
                let page = self.windows.get(&window).and_then(Model::active);
                if (url.starts_with("https://") || url.starts_with("http://"))
                    && let Some(t) = page
                    && engine.start_download(t, &url).is_ok()
                {
                    self.toast(engine, window, "Saving the image to Downloads");
                }
                false
            }
            "bookmark_url" => {
                let url = vs(v, "url");
                if url.starts_with("https://") || url.starts_with("http://") {
                    let key = self.win_profile(window);
                    let store = self.stores.get(&key);
                    if store.bookmarks.find_url(&url).is_none() {
                        let title = if vs(v, "title").trim().is_empty() {
                            url.clone()
                        } else {
                            vs(v, "title")
                        };
                        store.bookmarks.add(&title, &url, now_secs());
                        store.bookmarks_dirty += 1;
                        store.save();
                    }
                    self.toast(engine, window, "Bookmarked");
                    self.dirty.insert(window);
                    self.refresh_library(engine, window);
                }
                false
            }
            // Ctrl+K › Paste copied files: files copied in File Explorer go
            // into the page as a paste (or into a focused upload box).
            "paste_files" => {
                let Some(t) = self.windows.get(&window).and_then(Model::active) else {
                    return Some(false);
                };
                match clipboard_files() {
                    Ok(files) if !files.is_empty() => {
                        let n = files.len();
                        let js = paste_files_js(&files);
                        let _ = engine.devtools_call(
                            t,
                            "Runtime.evaluate",
                            json!({"expression": js, "userGesture": true}),
                        );
                        engine.focus_tab(t);
                        self.toast(
                            engine,
                            window,
                            &if n == 1 {
                                "Pasted 1 file".to_owned()
                            } else {
                                format!("Pasted {n} files")
                            },
                        );
                    }
                    Ok(_) => self.toast(engine, window, "Copy files in File Explorer first"),
                    Err(e) => self.toast(engine, window, &e),
                }
                false
            }
            "pip" => {
                if let Some(t) = self.windows.get(&window).and_then(Model::active)
                    && let Ok(call) =
                        engine.devtools_call(t, "Runtime.evaluate", extras::pip_toggle_params())
                {
                    self.pip_toggle_calls.insert(call, window);
                }
                false
            }
            // Casting: WebView2 has no Cast (no Chromecast for tabs), so
            // Windows casts the whole screen to a wireless display.
            "cast_screen" => {
                #[cfg(windows)]
                {
                    if !caught("cast") {
                        let _ = std::process::Command::new("explorer")
                            .arg("ms-settings-connectabledevices:devicediscovery")
                            .spawn();
                    }
                    self.toast(
                        engine,
                        window,
                        "Pick your TV or wireless display to cast the screen (Win+K also opens Cast). Casting single tabs to Chromecast is not possible in dsurf.",
                    );
                }
                #[cfg(not(windows))]
                self.toast(
                    engine,
                    window,
                    "Casting is not available in dsurf on this system",
                );
                false
            }
            // Developers: see the page at phone, tablet or laptop size
            // (Ctrl+Shift+M steps through them; "device": "off" etc. picks).
            "device_preview" => {
                let Some(t) = tab.or_else(|| self.windows.get(&window).and_then(Model::active))
                else {
                    return Some(false);
                };
                let cur = self.device_mode.get(&t).copied().unwrap_or(0);
                let next = match v.get("device").and_then(Value::as_str) {
                    Some("phone") => 1,
                    Some("tablet") => 2,
                    Some("laptop") => 3,
                    Some("off") => 0,
                    _ => (cur + 1) % DEVICES.len(),
                };
                let (name, w, h, dpr, mobile) = DEVICES[next];
                if next == 0 {
                    self.device_mode.remove(&t);
                    let _ =
                        engine.devtools_call(t, "Emulation.clearDeviceMetricsOverride", json!({}));
                    let _ = engine.devtools_call(
                        t,
                        "Emulation.setTouchEmulationEnabled",
                        json!({"enabled": false}),
                    );
                    let _ = engine.devtools_call(
                        t,
                        "Emulation.setUserAgentOverride",
                        json!({"userAgent": ""}),
                    );
                } else {
                    self.device_mode.insert(t, next);
                    let _ = engine.devtools_call(
                        t,
                        "Emulation.setDeviceMetricsOverride",
                        json!({"width": w, "height": h, "deviceScaleFactor": dpr, "mobile": mobile}),
                    );
                    let _ = engine.devtools_call(
                        t,
                        "Emulation.setTouchEmulationEnabled",
                        json!({"enabled": mobile, "maxTouchPoints": 5}),
                    );
                    let ua = if mobile {
                        if w < 600 {
                            "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36"
                        } else {
                            "Mozilla/5.0 (Linux; Android 14; Pixel Tablet) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"
                        }
                    } else {
                        ""
                    };
                    let _ = engine.devtools_call(
                        t,
                        "Emulation.setUserAgentOverride",
                        json!({"userAgent": ua}),
                    );
                }
                // After the DevTools calls above have landed.
                let e = engine.clone();
                dsurf_engine_tauri::post_ui_delayed(200, move || {
                    let _ = e.reload(t, false);
                });
                let msg = if next == 0 {
                    "Back to the normal page size".to_owned()
                } else {
                    format!("Previewing as {name} ({w}×{h}) · Ctrl+Shift+M for the next size")
                };
                self.toast(engine, window, &msg);
                false
            }
            "site_permissions_get" | "site_permission_set" => {
                let web = self.windows.get(&window).and_then(|m| {
                    m.recent_order()
                        .into_iter()
                        .find(|t| !self.page_tabs.contains(t) && engine.ui_tab_page(*t).is_none())
                });
                match web {
                    Some(t) if cmd == "site_permissions_get" => engine.site_permissions(t),
                    Some(t) => engine.set_site_permission(
                        t,
                        &vs(v, "origin"),
                        &vs(v, "kind"),
                        &vs(v, "state"),
                    ),
                    None => engine.dock_execute(
                        window,
                        "window.dsurf && dsurf.sitePermissions && dsurf.sitePermissions([])",
                    ),
                }
                false
            }
            // Gather up to six live tabs' text in this space for "Compare
            // my open tabs" (then the panel asks; see agent_run).
            "back" => {
                if let Some(t) = tab {
                    let at_start = engine.tab_state(t).is_ok_and(|s| s.history_index == 0);
                    let enabled = crate::prefs::with(|p| p.close_on_back);
                    match self.openers.get(&t).copied() {
                        Some(opener)
                            if enabled && at_start && self.window_of(opener) == Some(window) =>
                        {
                            self.close_tab(engine, t);
                            model(self, window).activate(opener);
                            self.apply(engine, window);
                            engine.focus_tab(opener);
                            return Some(true);
                        }
                        _ => {
                            let _ = engine.go_back(t);
                        }
                    }
                }
                false
            }
            "forward" => {
                if let Some(tab) = tab {
                    let _ = engine.go_forward(tab);
                }
                false
            }
            "reload" | "hard_reload" => {
                if let Some(tab) = tab {
                    let _ = engine.reload(tab, cmd == "hard_reload");
                }
                false
            }
            "stop" => {
                if let Some(tab) = tab {
                    let _ = engine.stop(tab);
                }
                false
            }
            "translate_page" => {
                if let Some(t) = tab {
                    self.translate_page(engine, t);
                }
                false
            }
            "translate_done" => {
                self.on_translate_done(engine, window, v);
                false
            }
            "open_start" => {
                self.show_start(engine, window);
                false
            }
            // The Start page's search: open what was typed. From a New tab
            // (Start page tab) the page takes that tab's place.
            "start_go" => {
                if text.trim().is_empty() {
                    return Some(false);
                }
                let active = self.windows.get(&window).and_then(Model::active);
                let start_tab = tab
                    .or(active)
                    .filter(|t| engine.ui_tab_page(*t).as_deref() == Some("start.html"));
                engine.dock_hide(window);
                self.run(
                    engine,
                    window,
                    "navigate",
                    &json!({"cmd": "navigate", "text": text, "new_tab": true}),
                );
                if let Some(t) = start_tab {
                    // Gone without a trace (not a "recently closed" tab).
                    if let Some(m) = self.windows.get_mut(&window) {
                        m.remove_tab(t);
                    }
                    self.meta.remove(&t);
                    self.page_tabs.remove(&t);
                    let _ = engine.close_tab(t);
                    self.apply(engine, window);
                }
                true
            }
            // Suggestions under the Start page's search field.
            "start_suggest" => {
                let q = Value::String(text.to_owned());
                let key = self.win_profile(window);
                let store = self.stores.get(&key);
                let off = crate::prefs::with(|p| !p.search_suggestions);
                // Empty field: the sites visited last.
                let (hits, marks) = if off {
                    (Vec::new(), Vec::new())
                } else if text.trim().is_empty() {
                    (store.history.recent(6), Vec::new())
                } else {
                    let mut hits = store.history.search(text, now_secs(), 6);
                    with_page_text(store, text, &mut hits, 8);
                    (hits, store.bookmarks.search(text, 3))
                };
                let list = serde_json::to_value(&hits).unwrap_or(Value::Null);
                let marks = serde_json::to_value(&marks).unwrap_or(Value::Null);
                engine.dock_execute(
                    window,
                    &format!("window.dsurf && dsurf.startSuggest && dsurf.startSuggest({q}, {list}, {marks})"),
                );
                self.web_suggest(window, text, false);
                false
            }
            "start_search" => {
                // Typing on the Start page moves to the command bar, which
                // has suggestions; the Start page closes.
                engine.dock_hide(window);
                self.open_float_with(engine, window, "new", text.to_owned());
                false
            }
            "palette" => {
                self.open_float(engine, window, "command");
                false
            }
            "peek" => {
                let compact = self.windows.get(&window).is_some_and(|m| m.compact);
                if compact && self.peeking.insert(window) {
                    engine.animate_sidebar_width(window, sidebar_width());
                    self.dirty.insert(window);
                }
                false
            }
            // Ctrl+Alt+S: show or hide the sidebar while in compact mode.
            "toggle_peek" => {
                if self.peeking.contains(&window) {
                    self.end_peek(engine, window);
                } else if self.windows.get(&window).is_some_and(|m| m.compact) {
                    self.peeking.insert(window);
                    engine.animate_sidebar_width(window, sidebar_width());
                    self.dirty.insert(window);
                }
                false
            }
            "end_peek" => {
                self.end_peek(engine, window);
                false
            }
            "focus_content" => {
                if let Some(tab) = tab {
                    engine.focus_tab(tab);
                }
                self.end_peek(engine, window);
                false
            }
            "find" => {
                if text.is_empty() && v.get("text").is_none() {
                    // Shortcut: the find field in the sidebar (not the
                    // address popup). A compact sidebar slides out for it.
                    let compact = self.windows.get(&window).is_some_and(|m| m.compact);
                    if compact && self.peeking.insert(window) {
                        engine.animate_sidebar_width(window, sidebar_width());
                        self.dirty.insert(window);
                    }
                    engine.float_hide(window);
                    FLOAT_KEYS.store(0, std::sync::atomic::Ordering::SeqCst);
                    engine.focus_sidebar(window);
                    engine.ui_execute(window, "window.dsurf && dsurf.find()");
                } else if let Some(tab) = tab {
                    let forward = v.get("forward").and_then(Value::as_bool).unwrap_or(true);
                    let next = v.get("next").and_then(Value::as_bool).unwrap_or(false);
                    let _ = engine.find(tab, text, forward, next);
                }
                false
            }
            "zoom_in" | "zoom_out" | "zoom_reset" => {
                if let Some(tab) = tab {
                    let z = engine.zoom(tab).unwrap_or(0.0);
                    let level = match cmd {
                        "zoom_in" => z + ZOOM_STEP,
                        "zoom_out" => z - ZOOM_STEP,
                        _ => 0.0,
                    };
                    let _ = engine.set_zoom(tab, level.clamp(-4.0, 5.0));
                    self.remember_zoom(engine, tab);
                    self.dirty.insert(window);
                }
                false
            }
            "dark_site_toggle" => {
                if let Some(tab) = tab {
                    self.toggle_dark_site(engine, window, tab);
                }
                false
            }
            "devtools" => {
                if let Some(tab) = tab
                    && !caught("devtools")
                {
                    let _ = engine.show_devtools(tab);
                }
                false
            }
            "shields_site" => {
                let host = tab
                    .and_then(|t| engine.tab_state(t).ok())
                    .and_then(|s| omnibox::host_of(&s.current().url).map(str::to_owned));
                if let (Some(shields), Some(host)) = (&self.shields, host) {
                    let mode = match v.get("mode").and_then(Value::as_str) {
                        Some("off") => Some(dsurf_shields::Mode::Off),
                        Some("aggressive") => Some(dsurf_shields::Mode::Aggressive),
                        Some("standard") => Some(dsurf_shields::Mode::Standard),
                        _ => None,
                    };
                    let host = host.trim_start_matches("www.").to_owned();
                    match mode {
                        Some(m) => shields.set_site_mode(&host, m),
                        None => shields.clear_site_mode(&host),
                    }
                    if let Err(e) = shields.save_site_modes(&self.shields_sites) {
                        log(&format!("dsurf shields: cannot save site settings: {e}"));
                    }
                    if let Some(tab) = tab {
                        let _ = engine.reload(tab, false);
                    }
                    self.dirty.insert(window);
                }
                false
            }
            "float_ready" => {
                FLOAT_READY.with(|r| *r.borrow_mut().entry(window).or_default() += 1);
                self.push_state(engine, window);
                if engine.float_visible(window)
                    && let Some((m, u)) = self.float_pending.get(&window).cloned()
                {
                    let (m, u) = (Value::String(m), Value::String(u));
                    engine.float_execute(window, &format!("window.dsurf && dsurf.open({m}, {u})"));
                    engine.float_focus(window);
                }
                false
            }
            "ask" => {
                // Labelled text input in the floating bar; Enter runs `then`.
                let then = v.get("then").and_then(Value::as_str).unwrap_or("");
                const ALLOWED: &[&str] = &[
                    "vault_ask_password",
                    "new_live_folder",
                    "rename_tab",
                    "new_folder",
                    "tabset_save",
                    "tabset_rename",
                    "rename_folder",
                    "new_workspace",
                    "rename_workspace",
                    "set_workspace_icon",
                ];
                if ALLOWED.contains(&then) {
                    let payload = json!({
                        "label": v.get("label").and_then(Value::as_str).unwrap_or(""),
                        "value": v.get("value").and_then(Value::as_str).unwrap_or(""),
                        "cmd": then,
                        "args": v.get("args").cloned().unwrap_or(json!({})),
                    });
                    engine.float_show(window);
                    self.push_state(engine, window);
                    engine.float_execute(
                        window,
                        &format!("window.dsurf && dsurf.open('ask', {payload})"),
                    );
                    engine.float_focus(window);
                }
                false
            }
            "float_size" => {
                if let Some(h) = v.get("height").and_then(Value::as_i64) {
                    engine.float_resize(window, i32::try_from(h).unwrap_or(120));
                }
                false
            }
            // A blur while dsurf is in the background (another app, a
            // locked screen) or while the bar is still opening keeps it.
            "float_keys" => {
                let on = v.get("on").and_then(Value::as_bool).unwrap_or(false);
                let from = if v.get("from").and_then(Value::as_str) == Some("start") {
                    2
                } else {
                    1
                };
                FLOAT_KEYS.store(
                    if on { from } else { 0 },
                    std::sync::atomic::Ordering::SeqCst,
                );
                false
            }
            "bar_next" | "bar_prev" => {
                let step = if cmd == "bar_next" { 1 } else { -1 };
                let js = format!("window.dsurf && dsurf.barMove && dsurf.barMove({step})");
                match FLOAT_KEYS.load(std::sync::atomic::Ordering::SeqCst) {
                    1 => engine.float_execute(window, &js),
                    2 => engine.dock_execute(window, &js),
                    _ => {}
                }
                false
            }
            "float_close" => {
                FLOAT_KEYS.store(0, std::sync::atomic::Ordering::SeqCst);
                self.switching.remove(&window);
                engine.float_hide(window);
                FLOAT_KEYS.store(0, std::sync::atomic::Ordering::SeqCst);
                if v.get("focus_content")
                    .and_then(Value::as_bool)
                    .unwrap_or(true)
                    && let Some(t) = tab
                {
                    engine.focus_tab(t);
                }
                self.end_peek(engine, window);
                false
            }
            "glance_close" | "escape" => {
                self.close_glance(engine, window);
                false
            }
            "glance_expand" | "glance_split" => {
                if let Some(url) = self.close_glance(engine, window) {
                    let prev = self.windows.get(&window).and_then(Model::active);
                    if let Some(new) = self.open_tab(engine, window, &url, false)
                        && cmd == "glance_split"
                        && let Some(p) = prev
                    {
                        model(self, window).split(&[p, new]);
                        self.apply(engine, window);
                    }
                }
                true
            }
            "share_email" => {
                if let Some(st) = tab.and_then(|t| engine.tab_state(t).ok()) {
                    let cur = st.current();
                    let enc = |x: &str| -> String {
                        x.bytes()
                            .map(|b| {
                                if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                                    (b as char).to_string()
                                } else {
                                    format!("%{b:02X}")
                                }
                            })
                            .collect()
                    };
                    let mailto =
                        format!("mailto:?subject={}&body={}", enc(&cur.title), enc(&cur.url));
                    open_external(&mailto);
                }
                false
            }
            "copy_url" | "copy_url_markdown" => {
                if let Some(s) = tab.and_then(|t| engine.tab_state(t).ok()) {
                    let cur = s.current();
                    // Copied links leave their tracking parameters behind.
                    let url = dsurf_shields::rewrite::clean_link(&cur.url);
                    if cmd == "copy_url" {
                        self.copy_to_clipboard(engine, window, &url, "Copied link");
                    } else {
                        let title = cur.title.replace(['[', ']'], "");
                        let md = format!(
                            "[{}]({})",
                            if title.is_empty() { &url } else { &title },
                            url
                        );
                        self.copy_to_clipboard(engine, window, &md, "Copied Markdown link");
                    }
                }
                false
            }
            _ => return None,
        })
    }
}
