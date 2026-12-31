//! Smaller browser features: private windows, opening a tab in another
//! profile, print / save page, tab auto-archive, automatic picture-in-picture
//! and "Continue in Work".

use dsurf_engine::{Engine, ProfileSpec, TabId, TabOptions, WindowId};
use dsurf_engine_tauri::WebEngine;
use dsurf_tabs::model::Model;
use serde_json::{Value, json};

use super::{Browser, Meta, now_secs};
use crate::{log, prefs};

/// Mozilla Readability (Apache-2.0, page/readability-LICENSE.md).
pub(super) const READABILITY: &str = include_str!("../../page/readability.js");
/// The reader overlay that uses it.
const READER: &str = include_str!("../../page/reader.js");

/// Runtime.evaluate params: put a playing, visible video into
/// picture-in-picture (with a user gesture, which PiP requires).
pub(super) fn pip_enter_params() -> Value {
    json!({
        "expression": "(() => { if (document.pictureInPictureElement || !document.pictureInPictureEnabled) return false; \
            const v = [...document.querySelectorAll('video')].find((v) => !v.paused && !v.ended && v.readyState > 2 && v.videoWidth > 0 && !v.disablePictureInPicture); \
            if (!v) return false; v.requestPictureInPicture().catch(() => {}); return true; })()",
        "userGesture": true,
        "returnByValue": true,
    })
}

/// Runtime.evaluate params: does the page play a video that could go PiP?
pub(super) fn pip_probe_params() -> Value {
    json!({
        "expression": "!document.pictureInPictureElement && document.pictureInPictureEnabled && [...document.querySelectorAll('video')].some((v) => !v.paused && !v.ended && v.readyState > 2 && v.videoWidth > 0 && !v.disablePictureInPicture)",
        "returnByValue": true,
    })
}

/// Runtime.evaluate params: the page's main video in or out of picture in
/// picture (Ctrl+Shift+]).
pub(super) fn pip_toggle_params() -> Value {
    json!({
        "expression": "(() => { if (document.pictureInPictureElement) { document.exitPictureInPicture().catch(() => {}); return 'out'; } \
            if (!document.pictureInPictureEnabled) return 'off'; \
            const vs = [...document.querySelectorAll('video')].filter((v) => v.videoWidth > 0 && !v.disablePictureInPicture); \
            const v = vs.find((v) => !v.paused) || vs.sort((a, b) => b.clientWidth * b.clientHeight - a.clientWidth * a.clientHeight)[0]; \
            if (!v) return 'none'; v.requestPictureInPicture().catch(() => {}); return 'in'; })()",
        "userGesture": true,
        "returnByValue": true,
    })
}

/// Runtime.evaluate params: back in the tab, the video returns from PiP.
pub(super) fn pip_exit_params() -> Value {
    json!({
        "expression": "document.pictureInPictureElement ? (document.exitPictureInPicture().catch(() => {}), true) : false",
        "userGesture": true,
        "returnByValue": true,
    })
}

impl Browser {
    /// Extra commands; `None` = not one of them.
    pub(super) fn run_extras(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        cmd: &str,
        v: &Value,
        tab: Option<TabId>,
    ) -> Option<bool> {
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
        Some(match cmd {
            // ------------------------------------------------ private window
            "new_private_window" => {
                let url = Some(s("url"))
                    .filter(|u| u.starts_with("http"))
                    .unwrap_or_else(|| crate::DEFAULT_URL.to_owned());
                self.new_private_window(engine, &url);
                false
            }
            // ------------------------------------------------ open in profile
            "open_in_profile" => {
                let url = s("url");
                if !(url.starts_with("https://") || url.starts_with("http://")) {
                    return Some(false);
                }
                let id = s("profile");
                let profile = if id.is_empty() {
                    Some(self.profile)
                } else {
                    self.profile_named(engine, &id)
                };
                let Some(profile) = profile else {
                    return Some(false);
                };
                if self.private_windows.contains(&window) {
                    return Some(false);
                }
                match engine.open_tab(
                    window,
                    &url,
                    TabOptions {
                        background: true,
                        profile: Some(profile),
                        ..Default::default()
                    },
                ) {
                    Ok(t) => {
                        self.meta.insert(t, Meta::default());
                        if let Some(m) = self.windows.get_mut(&window) {
                            m.add_tab(t, false);
                        }
                        self.apply(engine, window);
                        let name = if id.is_empty() {
                            "Default".to_owned()
                        } else {
                            prefs::with(|p| {
                                p.profiles
                                    .iter()
                                    .find(|x| x.id == id)
                                    .map(|x| x.name.clone())
                            })
                            .unwrap_or(id)
                        };
                        self.toast(engine, window, &format!("Opened in the {name} profile"));
                    }
                    Err(e) => log(&format!("dsurf: open in profile: {e}")),
                }
                true
            }
            // ------------------------------------------------ print / save
            "print" => {
                if let Some(t) = tab {
                    engine.print(t);
                }
                false
            }
            "save_page" => {
                let Some(t) = tab else { return Some(false) };
                let title = engine
                    .tab_state(t)
                    .map(|s| s.current().title.clone())
                    .unwrap_or_default();
                match engine.devtools_call(t, "Page.captureSnapshot", json!({"format": "mhtml"})) {
                    Ok(call) => {
                        self.save_page_calls.insert(call, (window, title));
                    }
                    Err(e) => self.toast(engine, window, &format!("Could not save the page: {e}")),
                }
                false
            }
            // ------------------------------------------------ reader view
            "reader_view" | "read_aloud" => {
                let Some(t) = tab else { return Some(false) };
                let url = engine
                    .tab_state(t)
                    .map(|s| s.current().url.clone())
                    .unwrap_or_default();
                if !url.starts_with("http") {
                    return Some(false);
                }
                let saved = crate::prefs::with(|p| {
                    json!({"size": p.reader_size, "width": p.reader_width, "font": p.reader_font,
                        "rate": p.reader_rate, "speak": cmd == "read_aloud"})
                });
                let expr = format!(
                    "(() => {{ {READABILITY}\n const DSURF_READER = {saved};\n return (\n{READER}\n); }})()"
                );
                match engine.devtools_call(
                    t,
                    "Runtime.evaluate",
                    // Pages may speak only after the user did something.
                    json!({"expression": expr, "returnByValue": true, "userGesture": true}),
                ) {
                    Ok(call) => {
                        self.reader_calls.insert(call, window);
                    }
                    Err(e) => log(&format!("dsurf: reader view: {e}")),
                }
                false
            }
            // ------------------------------------------------ default browser, updates
            "make_default_browser" => {
                match crate::default_browser::make_default() {
                    Ok(m) => self.toast(engine, window, &m),
                    Err(e) => self.toast(engine, window, &format!("Could not register dsurf: {e}")),
                }
                false
            }
            "check_update" => {
                std::thread::spawn(move || {
                    let r = match crate::default_browser::check_update() {
                        Ok(Some(u)) => json!({
                            "cmd": "update_result", "state": "available", "version": u.version,
                            "page": u.page, "asset": u.asset, "installable": u.setup.is_some(),
                        }),
                        Ok(None) => json!({"cmd": "update_result", "state": "current"}),
                        Err(e) => json!({"cmd": "update_result", "state": "error", "error": e}),
                    };
                    super::on_command(window, r.to_string());
                });
                false
            }
            // One click: download, verify and run the installer, then quit
            // (the installer starts dsurf again). The source is looked up
            // again here, never taken from the page.
            "update_install" => {
                std::thread::spawn(move || {
                    let say = |state: &str, error: &str| {
                        super::on_command(
                            window,
                            json!({"cmd": "update_result", "state": state, "error": error})
                                .to_string(),
                        );
                    };
                    say("downloading", "");
                    match crate::default_browser::check_update() {
                        Ok(Some(crate::default_browser::Update {
                            setup: Some((url, sum)),
                            ..
                        })) => match crate::default_browser::install_update(&url, &sum) {
                            Ok(()) => {
                                say("installing", "");
                                super::on_command(
                                    window,
                                    json!({"cmd": "quit_for_update"}).to_string(),
                                );
                            }
                            Err(e) => say("error", &e),
                        },
                        Ok(_) => say("error", "no installer for this release"),
                        Err(e) => say("error", &e),
                    }
                });
                false
            }
            // Install the update downloaded in the background, now.
            "update_apply" => {
                let sure = v.get("sure").and_then(Value::as_bool) == Some(true);
                if !sure && self.call_holds_quit(engine, window, "update_apply") {
                    return Some(false);
                }
                if let Some((_, path)) = self.update_ready.take() {
                    match crate::default_browser::run_installer(&path, true) {
                        Ok(()) => {
                            crate::log("dsurf: restarting for the update");
                            dsurf_engine_tauri::quit();
                        }
                        Err(e) => {
                            self.toast(engine, window, &format!("Could not start the update: {e}"));
                        }
                    }
                }
                false
            }
            "quit_for_update" => {
                crate::log("dsurf: quitting for the update");
                dsurf_engine_tauri::quit();
                false
            }
            "update_result" => {
                let data = json!({
                    "state": s("state"), "version": s("version"), "page": s("page"),
                    "asset": s("asset"), "error": s("error"),
                    "installable": v.get("installable").and_then(Value::as_bool).unwrap_or(false),
                });
                engine.dock_execute(
                    window,
                    &format!("window.dsurf && dsurf.updateResult && dsurf.updateResult({data})"),
                );
                false
            }
            "open_update" => {
                // Only the release page or asset the check returned.
                let url = s("url");
                if url.starts_with("https://github.com/Dhanuzh/dsurf/") {
                    self.open_tab(engine, window, &url, false);
                }
                false
            }
            // ------------------------------------------------ Continue in Work
            "continue_in_work" => {
                let q = s("q");
                let a: String = s("a").chars().take(6000).collect();
                if q.trim().is_empty() {
                    return Some(false);
                }
                let page = tab
                    .and_then(|t| engine.tab_state(t).ok())
                    .map(|st| st.current().url.clone())
                    .filter(|u| u.starts_with("http"))
                    .unwrap_or_default();
                let mut goal = q.trim().to_owned();
                if !page.is_empty() {
                    goal.push_str(&format!("\n\nPage: {page}"));
                }
                if !a.trim().is_empty() {
                    goal.push_str(&format!("\n\nWhat the chat found so far:\n{a}"));
                }
                self.open_page_tab(engine, window, "work.html");
                self.run(
                    engine,
                    window,
                    "work_start",
                    &json!({"cmd": "work_start", "text": goal}),
                );
                self.dirty.insert(window);
                false
            }
            _ => return None,
        })
    }

    /// A window in a throwaway profile: no history, no session, its cookies
    /// gone when the last private window closes.
    pub(super) fn new_private_window(
        &mut self,
        engine: &mut WebEngine,
        url: &str,
    ) -> Option<WindowId> {
        let profile = match self.private_profile {
            Some(p) => p,
            None => {
                let spec = ProfileSpec {
                    name: "Private".into(),
                    purpose: dsurf_engine::ProfilePurpose::User,
                    storage: dsurf_engine::ProfileStorage::Ephemeral,
                };
                let p = engine
                    .load_profile(&spec)
                    .map_err(|e| log(&format!("dsurf: private profile: {e}")))
                    .ok()?;
                self.private_profile = Some(p);
                p
            }
        };
        let window = engine.open_window(profile).ok()?;
        let mut model = Model::default();
        model.rename_workspace(model.workspace().id, "Private", Some("ph:eye-slash"));
        self.windows.insert(window, model);
        self.private_windows.insert(window);
        self.open_tab(engine, window, url, false);
        Some(window)
    }

    /// Write a captured MHTML page snapshot to the downloads folder.
    pub(super) fn save_page(
        &mut self,
        engine: &WebEngine,
        window: WindowId,
        title: &str,
        result: Option<Value>,
    ) {
        let Some(data) = result
            .as_ref()
            .and_then(|v| v["data"].as_str())
            .map(str::to_owned)
        else {
            self.toast(engine, window, "Could not save the page");
            return;
        };
        let safe: String = title
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == ' ' || c == '-' {
                    c
                } else {
                    ' '
                }
            })
            .collect::<String>()
            .split_whitespace()
            .take(10)
            .collect::<Vec<_>>()
            .join(" ");
        let dir = prefs::with(|p| p.download_dir.clone());
        let dir = if dir.is_empty() {
            crate::downloads_dir()
        } else {
            std::path::PathBuf::from(dir)
        };
        let mut path = dir.join(format!(
            "{}.mhtml",
            if safe.is_empty() { "page" } else { &safe }
        ));
        let mut n = 1;
        while path.exists() {
            n += 1;
            path = dir.join(format!(
                "{} ({n}).mhtml",
                if safe.is_empty() { "page" } else { &safe }
            ));
        }
        match std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, data)) {
            Ok(()) => self.toast(engine, window, &format!("Page saved to {}", path.display())),
            Err(e) => self.toast(engine, window, &format!("Page not saved: {e}")),
        }
    }

    /// Close regular tabs nobody looked at for `archive_after_hours` (Arc's
    /// auto-archive). Pinned tabs, essentials, folders, playing tabs and the
    /// active/split tabs stay; closed ones can be reopened from the Library.
    pub(super) fn archive_idle_tabs(&mut self, engine: &mut WebEngine) {
        let hours = prefs::with(|p| p.archive_after_hours);
        if hours == 0 {
            return;
        }
        let cutoff = now_secs().saturating_sub(u64::from(hours) * 3600);
        let mut idle = Vec::new();
        let mut unseen = Vec::new();
        for (w, m) in &self.windows {
            if Some(*w) == self.mcp_window || self.private_windows.contains(w) {
                continue;
            }
            let visible = m.visible();
            for ws in &m.workspaces {
                for t in &ws.tabs {
                    if visible.contains(t) || self.playing.contains(t) || engine.is_in_call(*t) {
                        continue;
                    }
                    let seen = self.meta.get(t).map_or(0, |x| x.last_seen);
                    if seen == 0 {
                        unseen.push(*t);
                    } else if seen < cutoff {
                        idle.push(*t);
                    }
                }
            }
        }
        // Tabs restored from the session count from now.
        for t in unseen {
            self.meta.entry(t).or_default().last_seen = now_secs();
        }
        for t in &idle {
            self.close_tab(engine, *t);
        }
        if !idle.is_empty() {
            log(&format!("dsurf: archived {} idle tab(s)", idle.len()));
        }
    }
}

/// Idle-tab test hook: pretend `tab` was last seen `secs_ago`.
pub(crate) fn age_tab(b: &mut Browser, tab: TabId, secs_ago: u64) {
    b.meta.entry(tab).or_default().last_seen = now_secs().saturating_sub(secs_ago);
}
