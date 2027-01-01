//! Full-page and docked panels: Settings, Library, Boosts, onboarding,
//! plus the commands behind them (profiles, mods, shortcuts, space themes,
//! share). Split out of `browser.rs`; same `Browser` state.

use dsurf_engine::{Engine, Lifecycle, ProfileId};
use dsurf_engine::{TabId, TabOptions, WindowId};
use dsurf_engine_tauri::WebEngine;
use serde_json::{Value, json};

use super::{Browser, Meta, log, now_secs};
use crate::prefs::{self, Boost, Mod, ProfileInfo};

/// Width of the Boost editor docked on the right.
const BOOST_WIDTH: i32 = 340;

/// Fonts offered by the Boost editor (any installed font also works).
const BOOST_FONTS: &[&str] = &[
    "system-ui, sans-serif",
    "Inter, system-ui, sans-serif",
    "Segoe UI, sans-serif",
    "Georgia, serif",
    "Charter, Georgia, serif",
    "Palatino Linotype, Palatino, serif",
    "Verdana, sans-serif",
    "Trebuchet MS, sans-serif",
    "Comic Sans MS, cursive",
    "Consolas, ui-monospace, monospace",
    "OpenDyslexic, Comic Sans MS, sans-serif",
];

/// Chromium zoom level for a zoom percentage (factor = 1.2^level).
fn zoom_level(percent: u32) -> f64 {
    (f64::from(percent) / 100.0).ln() / 1.2f64.ln()
}

/// `#rrggbb` → opaque ARGB.
fn parse_hex(c: &str) -> Option<u32> {
    let h = c.strip_prefix('#')?;
    if h.len() != 6 {
        return None;
    }
    u32::from_str_radix(h, 16).ok().map(|rgb| 0xFF00_0000 | rgb)
}

impl Browser {
    /// Commands of the panels; `None` = not a panel command.
    pub(super) fn run_panel(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        cmd: &str,
        v: &Value,
        tab: Option<TabId>,
    ) -> Option<bool> {
        let text = v.get("text").and_then(Value::as_str).unwrap_or("");
        if let Some(page) = cmd.strip_suffix("_ready") {
            super::PANEL_READY.with(|r| *r.borrow_mut().entry(page.to_owned()).or_default() += 1);
        }
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
        Some(match cmd {
            // ------------------------------------------------ settings
            "open_settings" => {
                self.panel_pane = s("pane");
                if !self.panel_pane.is_empty() && self.page_open(engine, window, "settings.html") {
                    self.push_settings(engine, window);
                }
                self.open_page_tab(engine, window, "settings.html");
                false
            }
            "open_settings_shortcuts" | "open_settings_mods" | "open_settings_extensions" => {
                self.panel_pane = cmd.trim_start_matches("open_settings_").to_owned();
                if self.page_open(engine, window, "settings.html") {
                    self.push_settings(engine, window);
                }
                self.open_page_tab(engine, window, "settings.html");
                false
            }
            // Live sidebar resize while the edge is dragged; the final width
            // is saved with pref_set (sidebar_width) on release.
            "sidebar_drag" => {
                let w = v
                    .get("width")
                    .and_then(Value::as_i64)
                    .unwrap_or(0)
                    .clamp(200, 420);
                let compact = self.windows.get(&window).is_some_and(|m| m.compact);
                if !compact {
                    engine.set_sidebar_width(window, i32::try_from(w).unwrap_or(264));
                }
                false
            }
            // Live resize of the right panel while its edge is dragged; the
            // width is saved with pref_set (agent_width) on release.
            "dock_drag" => {
                let w = v
                    .get("width")
                    .and_then(Value::as_i64)
                    .unwrap_or(0)
                    .clamp(300, 900);
                if let Some(page) = engine.dock_page(window)
                    && page == "agent.html"
                {
                    engine.dock_show(window, &page, i32::try_from(w).unwrap_or(380));
                }
                false
            }
            // ------------------------------------------------ agent chats
            "chats_list" | "chats_save" | "chats_delete" => {
                let key = self.win_profile(window);
                let dir = self.stores.dir(&key);
                let path = dir.join("dsurf-chats.json");
                let mut chats: Vec<Value> = std::fs::read(&path)
                    .ok()
                    .and_then(|b| serde_json::from_slice(&b).ok())
                    .unwrap_or_default();
                let id = v.get("id").and_then(Value::as_u64).unwrap_or(0);
                if cmd == "chats_save" {
                    let clip = |s: &str, n: usize| s.chars().take(n).collect::<String>();
                    let turn = &v["turn"];
                    let t = json!({
                        "q": clip(turn["q"].as_str().unwrap_or(""), 4000),
                        "a": clip(turn["a"].as_str().unwrap_or(""), 20_000),
                        "mode": if turn["mode"] == "act" { "act" } else { "ask" },
                    });
                    let now = now_secs() * 1000;
                    if let Some(c) = chats.iter_mut().find(|c| c["id"].as_u64() == Some(id)) {
                        if let Some(turns) = c["turns"].as_array_mut() {
                            turns.push(t);
                            if turns.len() > 60 {
                                turns.remove(0);
                            }
                        }
                        c["at"] = json!(now);
                    } else if id > 0 {
                        let title = clip(v["turn"]["q"].as_str().unwrap_or("Chat"), 80);
                        chats.push(json!({"id": id, "title": title, "at": now, "turns": [t]}));
                    }
                    chats.sort_by(|a, b| b["at"].as_u64().cmp(&a["at"].as_u64()));
                    chats.truncate(50);
                } else if cmd == "chats_delete" {
                    chats.retain(|c| c["id"].as_u64() != Some(id));
                }
                if cmd != "chats_list" && !dir.as_os_str().is_empty() {
                    crate::bgwrite::save(&path, &serde_json::to_vec(&chats).unwrap_or_default());
                }
                if cmd != "chats_save" {
                    let list = Value::Array(chats);
                    engine.dock_execute(
                        window,
                        &format!("window.dsurf && dsurf.chats && dsurf.chats({list})"),
                    );
                }
                false
            }
            "theme_picker" => {
                engine.ui_execute(
                    window,
                    "window.dsurf && dsurf.themePicker && dsurf.themePicker()",
                );
                false
            }
            "open_agents" => {
                self.open_page_tab(engine, window, "agents.html");
                false
            }
            "agents_ready" => {
                self.push_state(engine, window);
                self.push_agents(engine, window);
                false
            }
            "open_library" => {
                self.open_page_tab(engine, window, "library.html");
                false
            }
            // Ctrl+J: the Library at Downloads.
            "open_downloads" | "open_saved_tabs" => {
                let section = if cmd == "open_downloads" {
                    "downloads"
                } else {
                    "saved"
                };
                self.open_page_tab(engine, window, "library.html");
                let js = format!("window.dsurf && dsurf.section && dsurf.section('{section}')");
                engine.dock_execute(window, &js);
                // A Library opened just now is not listening yet.
                dsurf_engine_tauri::post_ui_delayed(600, move || {
                    crate::browser::on_command(
                        window,
                        serde_json::json!({"cmd": "library_section", "text": section}).to_string(),
                    );
                });
                false
            }
            "library_section" => {
                let js = format!(
                    "window.dsurf && dsurf.section && dsurf.section({})",
                    Value::String(text.to_owned())
                );
                engine.dock_execute(window, &js);
                false
            }
            "sync_now" => {
                self.sync_tick(engine, true);
                false
            }
            // Settings › Sync › Encryption: set (text) or remove (empty).
            "sync_passphrase" => {
                let pass = v.get("text").and_then(Value::as_str).unwrap_or_default();
                if !pass.is_empty() && pass.chars().count() < 8 {
                    self.toast(engine, window, "Use at least 8 characters");
                    return Some(false);
                }
                if pass.is_empty() {
                    self.sync_status.unseal = crate::vault::sync_passphrase();
                }
                let ok = crate::vault::set_sync_passphrase((!pass.is_empty()).then_some(pass));
                self.toast(
                    engine,
                    window,
                    match (ok, pass.is_empty()) {
                        (false, _) => "Could not store the passphrase",
                        (true, false) => "Sync is now end-to-end encrypted",
                        (true, true) => "Sync encryption removed",
                    },
                );
                self.sync_tick(engine, true);
                false
            }
            // Settings › AI Agent › Activity.
            "agent_log" | "agent_log_clear" => {
                if cmd == "agent_log_clear" {
                    crate::agent_log::clear();
                }
                let list =
                    serde_json::to_string(&crate::agent_log::recent(200)).unwrap_or_default();
                engine.dock_execute(
                    window,
                    &format!("window.dsurf && dsurf.agentLog && dsurf.agentLog({list})"),
                );
                self.push_agents(engine, window);
                false
            }
            // Hovering a sidebar tab: its last snapshot, if any.
            "tab_preview" => {
                if let Some(t) = tab
                    && let Some(img) = self.thumbs.get(&t)
                {
                    let js = format!(
                        "window.dsurf && dsurf.preview({},{})",
                        t.0,
                        serde_json::Value::String(img.clone())
                    );
                    engine.ui_execute(window, &js);
                }
                false
            }
            // The close button of a dsurf page shown as a tab.
            "page_tab_close" => {
                let page = s("page");
                let tabs = self
                    .windows
                    .get(&window)
                    .map(|m| m.all_tabs())
                    .unwrap_or_default();
                if let Some(t) = tabs
                    .into_iter()
                    .find(|t| engine.ui_tab_page(*t).as_deref() == Some(page.as_str()))
                {
                    self.close_tab(engine, t);
                } else if engine.dock_page(window).as_deref() == Some(page.as_str()) {
                    engine.dock_hide(window);
                }
                self.dirty.insert(window);
                false
            }
            "open_welcome" => {
                engine.dock_show(window, "welcome.html", 0);
                false
            }
            "dock_close" => {
                engine.dock_hide(window);
                if let Some(t) = tab {
                    engine.focus_tab(t);
                }
                false
            }
            "settings_ready" => {
                self.push_state(engine, window);
                self.push_settings(engine, window);
                false
            }
            "pref_set" => {
                let patch = v.get("patch").cloned().unwrap_or(Value::Null);
                match prefs::update(|p| p.patch(&patch)) {
                    Ok(changed) => self.apply_prefs(engine, &changed),
                    Err(e) => self.toast(engine, window, &format!("Not saved: {e}")),
                }
                self.refresh_settings(engine);
                false
            }
            "pref_reset" => {
                prefs::update(|p| {
                    let keep = (
                        std::mem::take(&mut p.mods),
                        std::mem::take(&mut p.boosts),
                        std::mem::take(&mut p.profiles),
                        std::mem::take(&mut p.site_scripts),
                    );
                    // A backup that quietly stopped would be found too late.
                    let backup = (std::mem::take(&mut p.backup_dir), p.backup_at);
                    *p = prefs::Prefs::default();
                    (p.mods, p.boosts, p.profiles, p.site_scripts) = keep;
                    (p.backup_dir, p.backup_at) = backup;
                });
                self.apply_prefs(engine, &["*".to_owned()]);
                self.refresh_settings(engine);
                self.toast(engine, window, "Settings reset to defaults");
                false
            }
            "shortcut_set" => {
                let command = s("command");
                let combo = s("combo");
                let known = prefs::SHORTCUTS.iter().any(|(c, _, _)| *c == command);
                if !known || !prefs::valid_combo(&combo) {
                    self.toast(
                        engine,
                        window,
                        "Use Ctrl or Alt with a key, or a function key",
                    );
                } else if let Some(other) = (!combo.is_empty())
                    .then(|| self.shortcut_owner(&combo))
                    .flatten()
                    .filter(|o| *o != command)
                {
                    let label = prefs::SHORTCUTS
                        .iter()
                        .find(|(c, _, _)| *c == other)
                        .map_or(other.as_str(), |(_, l, _)| l);
                    self.toast(engine, window, &format!("{combo} is used by “{label}”"));
                } else {
                    prefs::update(|p| {
                        let dflt = prefs::SHORTCUTS
                            .iter()
                            .find(|(c, _, _)| *c == command)
                            .map(|(_, _, d)| *d)
                            .unwrap_or("");
                        if combo == dflt {
                            p.shortcuts.remove(&command);
                        } else {
                            p.shortcuts.insert(command.clone(), combo.clone());
                        }
                    });
                }
                self.refresh_settings(engine);
                false
            }
            "shortcut_reset" => {
                let command = s("command");
                prefs::update(|p| {
                    if command.is_empty() {
                        p.shortcuts.clear();
                    } else {
                        p.shortcuts.remove(&command);
                    }
                });
                self.refresh_settings(engine);
                false
            }
            // ------------------------------------------------ mods
            "mod_toggle" => {
                let id = s("id");
                let on = v.get("enabled").and_then(Value::as_bool).unwrap_or(false);
                prefs::update(|p| {
                    for m in p.mods.iter_mut().filter(|m| id == "*" || m.id == id) {
                        m.enabled = on;
                    }
                });
                self.reload_mods(engine);
                self.refresh_settings(engine);
                false
            }
            "mod_save" => {
                let name = s("name").trim().to_owned();
                let css = s("css");
                if name.is_empty() || css.len() > 256 * 1024 {
                    self.toast(
                        engine,
                        window,
                        "A mod needs a name (and at most 256 KB of CSS)",
                    );
                    return Some(false);
                }
                let id = s("id");
                prefs::update(
                    |p| match p.mods.iter_mut().find(|m| m.id == id && !id.is_empty()) {
                        Some(m) if !m.builtin => {
                            m.name = name;
                            m.css = css;
                            m.description = s("description");
                        }
                        Some(_) => {}
                        None => p.mods.push(Mod {
                            id: format!("user-{}", now_secs()),
                            name,
                            description: s("description"),
                            css,
                            enabled: true,
                            builtin: false,
                        }),
                    },
                );
                self.reload_mods(engine);
                self.refresh_settings(engine);
                false
            }
            "mod_remove" => {
                let id = s("id");
                prefs::update(|p| p.mods.retain(|m| m.builtin || m.id != id));
                self.reload_mods(engine);
                self.refresh_settings(engine);
                false
            }
            "backup_export" => {
                let Some(root) = crate::profile_root() else {
                    return Some(false);
                };
                // Settings and bookmarks on disk first: some are written
                // in the background.
                self.save_history();
                crate::bgwrite::flush(3);
                let dir = prefs::with(|p| p.download_dir.trim().to_owned());
                let dir = if dir.is_empty() {
                    crate::downloads_dir()
                } else {
                    dir.into()
                };
                match crate::backup::export(root, &crate::browser::notes_folder(), &dir, text) {
                    Ok((path, n)) => {
                        crate::browser::show_in_folder(&path.to_string_lossy());
                        self.toast(
                            engine,
                            window,
                            &format!(
                                "Backed up {n} files to your download folder{} (passwords stay in the keychain)",
                                if text.is_empty() { "" } else { ", encrypted" }
                            ),
                        );
                    }
                    Err(e) => self.toast(
                        engine,
                        window,
                        &format!("Backup failed: {}", crate::bgwrite::reason(&e)),
                    ),
                }
                false
            }
            // The backup file, in parts: a whole one does not fit in a
            // command (history alone is often several MB).
            "backup_part" => {
                let n = |k: &str| v.get(k).and_then(Value::as_u64).unwrap_or(0) as usize;
                if n("i") == 0 {
                    self.backup_parts.clear();
                }
                if n("i") == self.backup_parts.len() {
                    self.backup_parts.push(text.to_owned());
                }
                if n("n") != self.backup_parts.len() {
                    return Some(false);
                }
                let file = std::mem::take(&mut self.backup_parts).concat();
                let Some(root) = crate::profile_root() else {
                    return Some(false);
                };
                match crate::backup::stage(root, &file, &s("password")) {
                    Ok(n) => self.toast_action(
                        engine,
                        window,
                        &format!("{n} files will be restored when dsurf next starts"),
                        "Quit dsurf now",
                        "quit_app",
                    ),
                    Err(e) => self.toast(engine, window, &e),
                }
                false
            }
            "quit_app" => {
                let sure = v.get("sure").and_then(Value::as_bool) == Some(true);
                if !sure && self.call_holds_quit(engine, window, "quit_app") {
                    return Some(false);
                }
                dsurf_engine_tauri::quit();
                false
            }
            "mods_export" => {
                let mine: Vec<Mod> =
                    prefs::with(|p| p.mods.iter().filter(|m| !m.builtin).cloned().collect());
                let text = serde_json::to_string_pretty(&mine).unwrap_or_default();
                self.copy_to_clipboard(
                    engine,
                    window,
                    &text,
                    &format!("Copied {} mods as JSON", mine.len()),
                );
                false
            }
            "mods_import" => {
                match serde_json::from_str::<Vec<Mod>>(text) {
                    Ok(list) => {
                        let n = prefs::update(|p| {
                            let mut n = 0;
                            for mut m in list.into_iter().filter(|m| !m.name.trim().is_empty()) {
                                m.builtin = false;
                                if m.id.is_empty() || p.mods.iter().any(|x| x.id == m.id) {
                                    m.id = format!("user-{}-{n}", now_secs());
                                }
                                p.mods.push(m);
                                n += 1;
                            }
                            n
                        });
                        self.toast(engine, window, &format!("Imported {n} mods"));
                        self.reload_mods(engine);
                    }
                    Err(e) => self.toast(engine, window, &format!("Not a mods file: {e}")),
                }
                self.refresh_settings(engine);
                false
            }
            // ------------------------------------------------ profiles
            "profile_new" => {
                let name = Some(s("name"))
                    .filter(|n| !n.trim().is_empty())
                    .unwrap_or_else(|| text.to_owned())
                    .trim()
                    .to_owned();
                if name.is_empty() {
                    return Some(false);
                }
                let info = prefs::update(|p| {
                    let id = prefs::profile_slug(&name, &p.profiles);
                    let info = ProfileInfo {
                        id,
                        name,
                        icon: prefs::icon_value(&s("icon"))
                            .unwrap_or_else(|| "ph:user-circle".into()),
                        color: Some(s("color"))
                            .filter(|c| parse_hex(c).is_some())
                            .unwrap_or_else(|| "#4aa3df".into()),
                    };
                    p.profiles.push(info.clone());
                    info
                });
                self.toast(engine, window, &format!("Profile “{}” created", info.name));
                self.refresh_settings(engine);
                self.dirty_all();
                false
            }
            "profile_update" => {
                let id = s("id");
                prefs::update(|p| {
                    if let Some(info) = p.profiles.iter_mut().find(|x| x.id == id) {
                        let name = s("name");
                        if !name.trim().is_empty() {
                            info.name = name.trim().to_owned();
                        }
                        if let Some(icon) = prefs::icon_value(&s("icon")) {
                            info.icon = icon;
                        }
                        let color = s("color");
                        if parse_hex(&color).is_some() {
                            info.color = color;
                        }
                    }
                });
                self.refresh_settings(engine);
                self.dirty_all();
                false
            }
            "profile_delete" => {
                let id = s("id");
                let used = self
                    .windows
                    .values()
                    .flat_map(|m| &m.workspaces)
                    .any(|w| w.profile == id);
                if used {
                    self.toast(
                        engine,
                        window,
                        "A space still uses this profile; change that space first",
                    );
                } else {
                    prefs::update(|p| p.profiles.retain(|x| x.id != id));
                    self.stores.drop_profile(&id);
                    if let Some(pid) = self.profile_ids.remove(&id) {
                        let _ = engine.unload_profile(pid);
                    }
                    self.toast(
                        engine,
                        window,
                        "Profile removed; its data is deleted on next start",
                    );
                }
                self.refresh_settings(engine);
                self.dirty_all();
                false
            }
            "set_workspace_profile" => {
                let ws = v
                    .get("workspace")
                    .and_then(Value::as_u64)
                    .and_then(|w| u32::try_from(w).ok());
                let id = s("profile");
                let known = id.is_empty() || prefs::with(|p| p.profiles.iter().any(|x| x.id == id));
                if let (Some(ws), true) = (ws, known) {
                    self.set_space_profile(engine, ws, &id);
                    let name = prefs::with(|p| {
                        p.profiles
                            .iter()
                            .find(|x| x.id == id)
                            .map_or_else(|| "Default".to_owned(), |x| x.name.clone())
                    });
                    self.toast(engine, window, &format!("Space now uses profile “{name}”"));
                    self.refresh_settings(engine);
                }
                true
            }
            "shields_set_host" => {
                let host = s("host");
                if let Some(sh) = &self.shields
                    && !host.is_empty()
                {
                    match s("mode").as_str() {
                        "off" => sh.set_site_mode(&host, dsurf_shields::Mode::Off),
                        "standard" => sh.set_site_mode(&host, dsurf_shields::Mode::Standard),
                        "aggressive" => sh.set_site_mode(&host, dsurf_shields::Mode::Aggressive),
                        _ => sh.clear_site_mode(&host),
                    }
                    if let Err(e) = sh.save_site_modes(&self.shields_sites) {
                        log(&format!("dsurf shields: cannot save site settings: {e}"));
                    }
                }
                self.refresh_settings(engine);
                false
            }
            "route_remove" => {
                let site = s("site");
                self.routes.retain(|(h, _)| *h != site);
                self.save_routes();
                self.refresh_settings(engine);
                false
            }
            // ------------------------------------------------ space theme
            "space_theme" => {
                let ws = v
                    .get("workspace")
                    .and_then(Value::as_u64)
                    .and_then(|w| u32::try_from(w).ok());
                let theme = v.get("theme").map(Value::to_string).unwrap_or_default();
                let color = s("color");
                if let (Some(ws), true) = (ws, theme.len() < 4096 && parse_hex(&color).is_some()) {
                    let ids: Vec<WindowId> = self.windows.keys().copied().collect();
                    for w in ids {
                        if let Some(space) = self
                            .windows
                            .get_mut(&w)
                            .and_then(|m| m.workspaces.iter_mut().find(|x| x.id == ws))
                        {
                            space.theme.clone_from(&theme);
                            space.color.clone_from(&color);
                            self.dirty.insert(w);
                        }
                    }
                }
                true
            }
            "window_bg" => {
                if let Some(argb) = parse_hex(&s("color")) {
                    engine.set_window_background(window, argb);
                    // The next start opens in this colour (not private
                    // windows: they are always dark).
                    if !self.private_windows.contains(&window) && Some(window) != self.mcp_window {
                        crate::remember_start_background(&s("color"));
                    }
                }
                false
            }
            // ------------------------------------------------ library
            "library_ready" | "library_query" => {
                self.push_state(engine, window);
                self.push_library(engine, window, text);
                false
            }
            "history_delete" => {
                let key = self.win_profile(window);
                let store = self.stores.get(&key);
                store.history.remove(&s("url"));
                store.history_dirty += 1;
                store.page_text.remove(&s("url"));
                store.page_text_dirty += 1;
                self.save_history();
                self.push_library(engine, window, "");
                false
            }
            "history_clear_range" => {
                let hours = v.get("hours").and_then(Value::as_u64).unwrap_or(0);
                let key = self.win_profile(window);
                let store = self.stores.get(&key);
                let n = if hours == 0 {
                    let n = store.history.len();
                    store.history.clear();
                    n
                } else {
                    store
                        .history
                        .clear_since(now_secs().saturating_sub(hours * 3600))
                };
                store.history_dirty += 1;
                // Page text has no per-visit dates: forgetting any range
                // forgets it all.
                store.page_text.clear();
                store.page_text_dirty += 1;
                self.save_history();
                self.toast(engine, window, &format!("Forgot {n} pages"));
                self.push_library(engine, window, "");
                false
            }
            "open_url" => {
                let url = s("url");
                if url.starts_with("https://") || url.starts_with("http://") {
                    engine.dock_hide(window);
                    match tab.filter(|_| !v.get("new_tab").and_then(Value::as_bool).unwrap_or(true))
                    {
                        Some(t) => {
                            let _ = engine.navigate(t, &url);
                            engine.focus_tab(t);
                        }
                        None => {
                            if let Some(t) = self.open_tab(engine, window, &url, false) {
                                engine.focus_tab(t);
                            }
                        }
                    }
                }
                true
            }
            "closed_reopen" => {
                engine.dock_hide(window);
                self.reopen_closed(engine, window);
                true
            }
            // ------------------------------------------------ boosts
            "boost_site" => {
                self.toggle_dock(engine, window, "boost.html", BOOST_WIDTH);
                false
            }
            "boost_ready" => {
                self.push_state(engine, window);
                self.push_boost(engine, window);
                false
            }
            "boost_set" => {
                let host = s("host");
                match v.get("boost").map(Boost::from_json) {
                    Some(Ok(b)) if !host.is_empty() => {
                        let size = b.size;
                        prefs::update(|p| p.boosts.insert(host.clone(), b));
                        self.apply_boost(engine, &host, Some(size));
                    }
                    Some(Err(e)) => self.toast(engine, window, &format!("Boost not saved: {e}")),
                    _ => {}
                }
                false
            }
            "boost_delete" => {
                let host = s("host");
                prefs::update(|p| p.boosts.remove(&host));
                self.apply_boost(engine, &host, Some(100));
                self.push_boost(engine, window);
                if self.page_open(engine, window, "library.html") {
                    self.push_library(engine, window, "");
                }
                false
            }
            // ------------------------------------------------ share
            "share_system" => {
                if let Some(st) = tab.and_then(|t| engine.tab_state(t).ok()) {
                    let cur = st.current().clone();
                    let shown = engine
                        .native_window_handle(window)
                        .map(|h| crate::share::share(h, &cur.title, &cur.url));
                    match shown {
                        Some(Ok(())) => {}
                        other => {
                            if let Some(Err(e)) = other {
                                log(&format!("dsurf: share sheet unavailable: {e}"));
                            }
                            self.copy_to_clipboard(
                                engine,
                                window,
                                &cur.url,
                                "Copied link to share",
                            );
                        }
                    }
                }
                false
            }
            // ------------------------------------------------ onboarding
            "welcome_ready" => {
                self.push_state(engine, window);
                let data = json!({
                    "engines": prefs::SEARCH_ENGINES.iter().map(|(id, name, _)| json!({"id": id, "name": name})).collect::<Vec<_>>(),
                    "search": prefs::with(|p| p.search_engine.clone()),
                    "glass_supported": dsurf_engine_tauri::glass_supported(),
                    "shields": self.shields.is_some(),
                });
                engine.dock_execute(window, &format!("window.dsurf && dsurf.welcome({data})"));
                false
            }
            "welcome_finish" => {
                let search = s("search");
                let shields = s("shields");
                let _ = prefs::update(|p| {
                    p.patch(&json!({"search_engine": search, "shields_default": if shields.is_empty() { p.shields_default.clone() } else { shields }}))
                });
                self.apply_prefs(engine, &["shields_default".to_owned()]);
                for url in v
                    .get("essentials")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .filter(|u| u.starts_with("https://"))
                    .take(12)
                {
                    if let Some(t) = self.open_tab(engine, window, url, true) {
                        let m = self.windows.get_mut(&window)?;
                        if !m.essentials.contains(&t) {
                            m.toggle_essential(t);
                        }
                    }
                }
                if let Some(color) = v
                    .get("color")
                    .and_then(Value::as_str)
                    .filter(|c| parse_hex(c).is_some())
                {
                    let m = self.windows.get_mut(&window)?;
                    let ws = m.current;
                    color.clone_into(&mut m.workspaces[ws].color);
                    m.workspaces[ws].theme.clear();
                }
                engine.dock_hide(window);
                self.run(engine, window, "welcome_dismiss", &Value::Null);
                self.apply(engine, window);
                true
            }
            _ => return None,
        })
    }

    /// Whether `page` shows in `window`, docked or as a tab.
    pub(super) fn page_open(&self, engine: &WebEngine, window: WindowId, page: &str) -> bool {
        engine.dock_page(window).as_deref() == Some(page)
            || self.windows.get(&window).is_some_and(|m| {
                m.all_tabs()
                    .into_iter()
                    .any(|t| engine.ui_tab_page(t).as_deref() == Some(page))
            })
    }

    /// Show a dsurf page (settings, library, work) as a tab, like Zen:
    /// switch to it if it is open, otherwise open it next to the others.
    pub(super) fn open_page_tab(&mut self, engine: &mut WebEngine, window: WindowId, page: &str) {
        // A page left docked full-size from before gives way to the tab.
        if engine.dock_page(window).as_deref() == Some(page) {
            engine.dock_hide(window);
        }
        let existing = self.windows.get(&window).and_then(|m| {
            m.all_tabs()
                .into_iter()
                .find(|t| engine.ui_tab_page(*t).as_deref() == Some(page))
        });
        let tab = match existing {
            Some(t) => {
                if let Some(m) = self.windows.get_mut(&window) {
                    m.activate(t);
                }
                t
            }
            None => {
                let url = format!(
                    "{}/{page}?w={}&tab=1",
                    dsurf_engine_tauri::ui_origin(),
                    window.0
                );
                let Ok(t) = engine.open_tab(
                    window,
                    &url,
                    dsurf_engine::TabOptions {
                        background: true,
                        ui: true,
                        ..Default::default()
                    },
                ) else {
                    return;
                };
                self.meta.insert(t, super::Meta::default());
                self.page_tabs.insert(t);
                if let Some(m) = self.windows.get_mut(&window) {
                    m.add_tab(t, false);
                }
                t
            }
        };
        self.apply(engine, window);
        engine.focus_tab(tab);
        self.dirty.insert(window);
    }

    /// A new tab on the Start page: a real tab ("New tab" in the list),
    /// focused, its search field ready. Searching replaces it with the
    /// page (see `start_go`).
    pub(super) fn open_start_tab(&mut self, engine: &mut WebEngine, window: WindowId) {
        if engine.dock_page(window).as_deref() == Some("start.html") {
            engine.dock_hide(window);
        }
        let Ok(t) = engine.open_tab(
            window,
            &start_url(window),
            dsurf_engine::TabOptions {
                background: true,
                ui: true,
                ..Default::default()
            },
        ) else {
            return;
        };
        self.meta.insert(t, super::Meta::default());
        self.page_tabs.insert(t);
        if let Some(m) = self.windows.get_mut(&window) {
            m.add_tab(t, false);
        }
        // The page was drawn ahead of time: what changed since then goes in
        // before it shows.
        self.push_start(engine, window);
        engine.dock_execute(
            window,
            &format!("window.dsurf && dsurf.tabShown && dsurf.tabShown({})", t.0),
        );
        self.apply(engine, window);
        engine.focus_tab_soon(t);
        self.dirty.insert(window);
    }

    /// Have the engine keep a finished Start page ready in `window`, so a
    /// new tab shows it whole.
    pub(super) fn prepare_start(&self, engine: &WebEngine, window: WindowId) {
        let wanted = prefs::with(|p| p.start_page)
            && !self.private_windows.contains(&window)
            && !self.little.contains(&window)
            && Some(window) != self.mcp_window;
        let url = start_url(window);
        engine.prepare_page(window, wanted.then_some(url.as_str()));
    }

    /// Show `page` in the dock, or hide the dock if it already shows it.
    fn toggle_dock(&mut self, engine: &mut WebEngine, window: WindowId, page: &str, width: i32) {
        if engine.dock_page(window).as_deref() == Some(page) {
            engine.dock_hide(window);
            if let Some(t) = self.windows.get(&window).and_then(|m| m.active()) {
                engine.focus_tab(t);
            }
        } else {
            engine.dock_show(window, page, width);
            engine.dock_focus(window);
        }
        self.dirty.insert(window);
    }

    fn dirty_all(&mut self) {
        let ids: Vec<WindowId> = self.windows.keys().copied().collect();
        self.dirty.extend(ids);
    }

    /// Command bound to `combo` (user override or default), if any.
    fn shortcut_owner(&self, combo: &str) -> Option<String> {
        prefs::with(|p| {
            p.shortcuts
                .iter()
                .find(|(_, c)| c.as_str() == combo)
                .map(|(cmd, _)| cmd.clone())
                .or_else(|| {
                    prefs::SHORTCUTS
                        .iter()
                        .find(|(cmd, _, d)| *d == combo && !p.shortcuts.contains_key(*cmd))
                        .map(|(cmd, _, _)| (*cmd).to_owned())
                })
        })
    }

    /// Put the runtime in line with the settings after `changed` keys
    /// changed (`"*"` = everything).
    pub(super) fn apply_prefs(&mut self, engine: &mut WebEngine, changed: &[String]) {
        let all = changed.iter().any(|c| c == "*");
        let has = |k: &str| all || changed.iter().any(|c| c == k);
        let p = prefs::get();
        if has("shields_default")
            && let Some(sh) = &self.shields
        {
            sh.set_default_mode(match p.shields_default.as_str() {
                "off" => dsurf_shields::Mode::Off,
                "aggressive" => dsurf_shields::Mode::Aggressive,
                _ => dsurf_shields::Mode::Standard,
            });
        }
        if has("download_dir") {
            let dir = if p.download_dir.trim().is_empty() {
                crate::downloads_dir()
            } else {
                std::path::PathBuf::from(p.download_dir.trim())
            };
            engine.set_download_dir(dir);
        }
        if has("download_sort") {
            engine.set_download_sort(&p.download_sort);
        }
        if has("sleep_after_minutes") || has("memory_mode") || has("tab_sleep") {
            crate::set_sleep_after(p.tab_sleep, p.sleep_after_minutes, &p.memory_mode);
        }
        if has("pinned_links_out") {
            self.pin_guard_all(engine);
        }
        if has("naps") {
            crate::set_naps(p.naps);
        }
        if has("motion") {
            engine.set_motion(match p.motion.as_str() {
                "on" => Some(true),
                "off" => Some(false),
                _ => None,
            });
        }
        if has("start_page") {
            for w in self.windows.keys() {
                self.prepare_start(engine, *w);
            }
        }
        if has("ai_off") {
            dsurf_engine_tauri::set_ai_menu(!p.ai_off);
        }
        if has("ai_off") && p.ai_off && !all {
            self.ai_stop_all(engine);
        }
        if has("recent_on_close") {
            for m in self.windows.values_mut() {
                m.prefer_recent = p.recent_on_close;
            }
        }
        if has("agent_width") {
            let w = super::agent_width();
            let ids: Vec<WindowId> = self.windows.keys().copied().collect();
            for id in ids {
                if engine.dock_page(id).as_deref() == Some("agent.html") {
                    engine.dock_show(id, "agent.html", w);
                }
            }
        }
        if has("sync_dir") && !all {
            self.sync_tick(engine, true);
        }
        if has("agent_sites") {
            dsurf_agent::safety::set_site_rules(prefs::AgentSite::rules(&p.agent_sites));
        }
        if has("agent_profile") && !all {
            // The agent window keeps the profile it was opened with: close
            // it so the next agent task opens with the new choice.
            if let Some(w) = self.mcp_window.take() {
                let _ = engine.close_window(w);
                self.windows.remove(&w);
            }
        }
        if has("glass") {
            engine.set_glass(p.glass);
        }
        if has("bookmarks_bar") {
            self.topbar_sig.clear();
        }
        if has("sidebar_width") || has("sidebar_narrow") {
            let ids: Vec<WindowId> = self.windows.keys().copied().collect();
            for w in ids {
                self.apply(engine, w);
            }
        }
        self.dirty_all();
    }

    /// Re-send the settings page's data to every window showing it.
    pub(super) fn refresh_settings(&mut self, engine: &mut WebEngine) {
        let ids: Vec<WindowId> = self.windows.keys().copied().collect();
        for w in ids {
            if self.page_open(engine, w, "settings.html") {
                self.push_settings(engine, w);
            }
        }
    }

    /// Settings page data.
    pub(super) fn push_settings(&mut self, engine: &WebEngine, window: WindowId) {
        let p = prefs::get();
        let Some(m) = self.windows.get(&window) else {
            return;
        };
        let agent = dsurf_llm::Settings::load(&self.agent_settings);
        let shortcuts: Vec<Value> = prefs::SHORTCUTS
            .iter()
            .map(|(cmd, label, dflt)| {
                json!({
                    "command": cmd,
                    "label": label,
                    "default": dflt,
                    "combo": p.shortcuts.get(*cmd).map_or(*dflt, String::as_str),
                    "custom": p.shortcuts.contains_key(*cmd),
                })
            })
            .collect();
        let sites: Vec<Value> = self
            .shields
            .as_ref()
            .map(|sh| {
                let mut v: Vec<_> = sh.site_modes().into_iter().collect();
                v.sort_by(|a, b| a.0.cmp(&b.0));
                v.into_iter()
                    .map(|(h, mode)| json!({"host": h, "mode": mode}))
                    .collect()
            })
            .unwrap_or_default();
        let data = json!({
            "prefs": p,
            "sync": self.sync_json(),
            "backup_running": self.backup_running,
            "pane": std::mem::take(&mut self.panel_pane),
            "search_engines": prefs::SEARCH_ENGINES.iter().map(|(id, name, t)| json!({"id": id, "name": name, "template": t})).collect::<Vec<_>>(),
            "shortcuts": shortcuts,
            "spaces": m.workspaces.iter().map(|w| json!({
                "id": w.id, "name": w.name, "icon": w.icon, "color": w.color,
                "profile": w.profile, "tabs": m.workspace_tabs(w.id).len(),
            })).collect::<Vec<_>>(),
            "routes": self.routes.iter().map(|(site, ws)| json!({"site": site, "space": ws})).collect::<Vec<_>>(),
            "shields": {"enabled": self.shields.is_some(), "sites": sites},
            "extensions": self.ext_json(window),
            "agent": {
                "backend": if agent.uses_dcode() { "dcode" } else { "claude" },
                "ready": agent.ready(),
                "model": agent.model_name(),
                "dcode_command": agent.dcode_command.clone().map(|c| c.join(" ")),
                "provider": agent.provider().id,
                "base_url": agent.endpoint(),
                "has_key": agent.resolved_key().is_some(),
                "agent_models": agent.agent_models,
                "fast": agent.fast == Some(true),
                "budget": agent.budget_cents.map(|c| format!("{:.2}", f64::from(c) / 100.0)),
                // Claude models with list prices (per million tokens).
                "claude_models": [
                    ["claude-opus-5-5", "Claude Opus 5.5 — best default ($4 in / $20 out)"],
                    ["claude-sonnet-5-5", "Claude Sonnet 5.5 — fast, cheaper ($2 / $10)"],
                    ["claude-haiku-5-5", "Claude Haiku 5.5 — cheapest, simple tasks ($0.10 / $0.50)"],
                    ["claude-fable-5-2", "Claude Fable 5.2 — most capable ($8 / $40)"],
                ],
                "providers": dsurf_llm::PROVIDERS.iter().map(|p| json!({
                    "id": p.id, "name": p.name, "needs_key": p.needs_key, "local": p.local,
                    "default_model": p.default_model, "base_url": p.base_url,
                })).collect::<Vec<_>>(),
            },
            "about": {
                "version": env!("CARGO_PKG_VERSION"),
                "engine": dsurf_engine_tauri::engine_version(),
                "profile_dir": crate::profile_root().map(|p| p.display().to_string()),
                "downloads_default": crate::downloads_dir().display().to_string(),
                "os": std::env::consts::OS,
                "is_default": crate::default_browser::is_default(),
                "update_ready": self.update_ready.as_ref().map(|u| u.0.clone()),
                "auto_update_here": crate::default_browser::auto_update_allowed(),
            },
        });
        engine.dock_execute(window, &format!("window.dsurf && dsurf.settings({data})"));
    }

    /// Agent Center data: finished tasks, the action log and the model.
    /// Running tasks, schedules and the panel's run come with the state.
    pub(super) fn push_agents(&mut self, engine: &WebEngine, window: WindowId) {
        if !self.page_open(engine, window, "agents.html") {
            return;
        }
        let agent = dsurf_llm::Settings::load(&self.agent_settings);
        let data = json!({
            "history": self.task_history,
            "log": crate::agent_log::recent(120),
            "now": super::now_secs(),
            "agent": {
                "backend": if agent.uses_dcode() { "dcode" } else { "claude" },
                "ready": agent.ready(),
                "model": super::model_label(&agent),
            },
        });
        engine.dock_execute(window, &format!("window.dsurf && dsurf.agents({data})"));
    }

    /// Library page data (history filtered by `q`).
    pub(super) fn push_library(&mut self, engine: &WebEngine, window: WindowId, q: &str) {
        let key = self.win_profile(window);
        let store = self.stores.get(&key);
        let history = if q.trim().is_empty() {
            store.history.recent(400)
        } else {
            store.history.search(q, now_secs(), 200)
        };
        let bookmarks = serde_json::to_value(&store.bookmarks.roots).unwrap_or(Value::Null);
        let closed: Vec<Value> = self
            .closed
            .iter()
            .rev()
            .filter_map(|c| c.history.get(c.index))
            .map(|e| json!({"url": e.url, "title": e.title}))
            .collect();
        let boosts: Vec<Value> = prefs::with(|p| {
            p.boosts
                .iter()
                .map(|(h, b)| json!({"host": h, "enabled": b.enabled, "color": b.color, "hue": b.hue, "invert": b.smart_invert, "font": b.font}))
                .collect()
        });
        let data = json!({
            "q": q,
            "tab": std::mem::take(&mut self.library_tab),
            "history": history,
            "bookmarks": bookmarks,
            "profile": prefs::with(|p| p.profiles.iter().find(|x| x.id == key).map(|x| x.name.clone())).unwrap_or_default(),
            "downloads": self.downloads,
            "closed": closed,
            "sets": self.tab_sets_json(&key, false),
            "boosts": boosts,
            "now": now_secs(),
        });
        engine.dock_execute(
            window,
            &format!("window.dsurf && dsurf.library && dsurf.library({data})"),
        );
    }

    /// Boost editor data for the active tab's site.
    fn push_boost(&self, engine: &WebEngine, window: WindowId) {
        let url = self
            .windows
            .get(&window)
            .and_then(|m| m.active())
            .and_then(|t| engine.tab_state(t).ok())
            .map(|s| s.current().url.clone())
            .unwrap_or_default();
        let host = prefs::boost_host(&url);
        let boost = host
            .as_ref()
            .and_then(|h| prefs::with(|p| p.boosts.get(h).cloned()));
        let data = json!({
            "host": host,
            "js": host.as_ref().and_then(|h| prefs::with(|p| p.site_scripts.get(h).cloned())),
            "exists": boost.is_some(),
            "boost": boost.unwrap_or_default(),
            "fonts": BOOST_FONTS,
        });
        engine.dock_execute(window, &format!("window.dsurf && dsurf.boost({data})"));
    }

    /// Re-style every open tab of `host` now (new pages get it from the
    /// page hook), and set its zoom.
    fn apply_boost(&mut self, engine: &mut WebEngine, host: &str, size: Option<u32>) {
        let css = prefs::with(|p| p.boosts.get(host).map(Boost::page_css).unwrap_or_default());
        let script = prefs::boost_script(&css);
        let tabs: Vec<TabId> = self
            .windows
            .values()
            .flat_map(dsurf_tabs::model::Model::all_tabs)
            .collect();
        for t in tabs {
            let Ok(st) = engine.tab_state(t) else {
                continue;
            };
            if prefs::boost_host(&st.current().url).as_deref() != Some(host) {
                continue;
            }
            if st.lifecycle == Lifecycle::Active || st.lifecycle == Lifecycle::Hidden {
                let _ = engine.devtools_call(
                    t,
                    "Runtime.evaluate",
                    json!({"expression": script, "returnByValue": true}),
                );
            }
            if let Some(pct) = size {
                let _ = engine.set_zoom(t, zoom_level(pct));
            }
        }
    }

    /// Load (once) the profile with id `id`; `""` = the window's default.
    pub(super) fn profile_named(&mut self, engine: &mut WebEngine, id: &str) -> Option<ProfileId> {
        if id.is_empty() || !prefs::valid_profile_id(id) {
            return None;
        }
        if let Some(p) = self.profile_ids.get(id) {
            return Some(*p);
        }
        if !prefs::with(|p| p.profiles.iter().any(|x| x.id == id)) {
            return None;
        }
        match engine.load_profile(&prefs::profile_spec(id)) {
            Ok(p) => {
                self.profile_ids.insert(id.to_owned(), p);
                Some(p)
            }
            Err(e) => {
                log(&format!("dsurf: cannot load profile {id}: {e}"));
                None
            }
        }
    }

    /// Bind space `ws` (in every window) to profile `id` and reopen its tabs
    /// in that profile, keeping their history and places.
    fn set_space_profile(&mut self, engine: &mut WebEngine, ws: u32, id: &str) {
        let profile = self.profile_named(engine, id);
        let ids: Vec<WindowId> = self.windows.keys().copied().collect();
        for w in ids {
            let Some(m) = self.windows.get_mut(&w) else {
                continue;
            };
            let Some(space) = m.workspaces.iter_mut().find(|x| x.id == ws) else {
                continue;
            };
            if space.profile == id {
                continue;
            }
            id.clone_into(&mut space.profile);
            for t in m.workspace_tabs(ws) {
                self.reprofile_tab(engine, w, t, profile);
            }
            self.apply(engine, w);
        }
    }

    /// Reopen `tab` in `profile` (`None` = the window's), same history and
    /// place; it loads again when shown.
    pub(super) fn reprofile_tab(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        tab: TabId,
        profile: Option<ProfileId>,
    ) -> Option<TabId> {
        let st = engine.tab_state(tab).ok()?;
        let opts = TabOptions {
            background: true,
            profile,
            ..Default::default()
        };
        let new = engine
            .restore_tab(window, st.history.clone(), st.history_index, opts)
            .ok()?;
        self.meta.insert(new, Meta::default());
        self.meta.remove(&tab);
        if let Some(o) = self.openers.remove(&tab) {
            self.openers.insert(new, o);
        }
        self.windows.get_mut(&window)?.replace_tab(tab, new);
        let _ = engine.close_tab(tab);
        Some(new)
    }

    /// Profile of the space that a new tab in `window` lands in.
    pub(super) fn space_profile(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        space: Option<u32>,
    ) -> Option<ProfileId> {
        let m = self.windows.get(&window)?;
        let id = match space {
            Some(s) => m.workspaces.iter().find(|w| w.id == s)?.profile.clone(),
            None => m.workspace().profile.clone(),
        };
        self.profile_named(engine, &id)
    }

    /// Tell every UI page to re-read `mods.css`.
    fn reload_mods(&self, engine: &WebEngine) {
        let js = "window.dsurfReloadMods && dsurfReloadMods()";
        for w in self.windows.keys() {
            engine.ui_execute(*w, js);
            engine.float_execute(*w, js);
            engine.dock_execute(*w, js);
        }
    }
}

/// The Start page of a new tab in `window`.
fn start_url(window: WindowId) -> String {
    format!(
        "{}/start.html?w={}&tab=1",
        dsurf_engine_tauri::ui_origin(),
        window.0
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_levels() {
        assert!(zoom_level(100).abs() < 1e-9);
        assert!((zoom_level(120) - 1.0).abs() < 1e-9);
        assert!(zoom_level(80) < 0.0);
    }

    #[test]
    fn hex() {
        assert_eq!(parse_hex("#7c6cf0"), Some(0xFF7C_6CF0));
        assert_eq!(parse_hex("7c6cf0"), None);
        assert_eq!(parse_hex("#fff"), None);
    }
}
