//! Per-site settings applied as pages load: remembered zoom, dsurf's dark
//! mode for sites without one, and a warning before a password goes over
//! plain `http`.

use super::*;

/// Dark mode for a site that has none: the page is inverted and images,
/// video and other pictures are inverted back (Dark Reader's simplest way).
const DARK_JS: &str = r#"(() => {
  if (document.getElementById('dsurf-dark')) return;
  const s = document.createElement('style');
  s.id = 'dsurf-dark';
  s.textContent = 'html{filter:invert(.92) hue-rotate(180deg)!important;background:#fff!important}' +
    'img,video,picture,canvas,iframe,embed,object,svg image,[style*="background-image"]{filter:invert(1) hue-rotate(180deg)!important}';
  (document.head || document.documentElement).appendChild(s);
})()"#;

const UNDARK_JS: &str = "document.getElementById('dsurf-dark')?.remove()";

/// A password field on a page sent without encryption.
const HTTP_PASSWORD_JS: &str = "!!document.querySelector('input[type=password]')";

impl Browser {
    /// A tab committed `url`: its site's zoom and dark mode.
    pub(super) fn site_on_commit(&mut self, engine: &mut WebEngine, tab: TabId, url: &str) {
        if !(url.starts_with("https://") || url.starts_with("http://")) {
            return;
        }
        let host = crate::prefs::site_host(url);
        let want = crate::prefs::with(|p| p.site_zoom.get(&host).copied()).unwrap_or(0.0);
        if (engine.zoom(tab).unwrap_or(0.0) - want).abs() > f64::EPSILON {
            let _ = engine.set_zoom(tab, want);
        }
        if self.is_dark_site(url) {
            self.page_js(engine, tab, DARK_JS);
        }
    }

    /// The page finished loading: dark mode again (the page may have
    /// replaced its head), and the http password check.
    pub(super) fn site_on_load(&mut self, engine: &mut WebEngine, tab: TabId) {
        let Ok(url) = engine.tab_state(tab).map(|s| s.current().url.clone()) else {
            return;
        };
        if self.is_dark_site(&url) {
            self.page_js(engine, tab, DARK_JS);
        }
        let local = omnibox::host_of(&url).is_some_and(|h| {
            h == "localhost" || h.ends_with(".localhost") || h.starts_with("127.") || h == "[::1]"
        });
        if url.starts_with("http://")
            && !local
            && !self.http_pw_warned.contains(&url)
            && let Ok(call) = engine.devtools_call(
                tab,
                "Runtime.evaluate",
                json!({"expression": HTTP_PASSWORD_JS, "returnByValue": true}),
            )
        {
            self.http_pw_calls.insert(call, (tab, url));
        }
    }

    /// The answer of the http password check.
    pub(super) fn http_pw_answer(
        &mut self,
        engine: &mut WebEngine,
        tab: TabId,
        url: String,
        has: bool,
    ) {
        if !has || !self.http_pw_warned.insert(url) {
            return;
        }
        log("dsurf: warned about a password field on an http page");
        if let Some(w) = self.window_of(tab) {
            self.toast(
                engine,
                w,
                "This page is not secure (http): a password typed here can be read by others on the network.",
            );
        }
    }

    /// Zoom changed in `tab`: remember it for its site.
    pub(super) fn remember_zoom(&self, engine: &WebEngine, tab: TabId) {
        let Ok(url) = engine.tab_state(tab).map(|s| s.current().url.clone()) else {
            return;
        };
        if !(url.starts_with("https://") || url.starts_with("http://")) {
            return;
        }
        let host = crate::prefs::site_host(&url);
        let level = engine.zoom(tab).unwrap_or(0.0);
        crate::prefs::update(|p| {
            if level.abs() < 1e-9 {
                p.site_zoom.remove(&host);
            } else {
                p.site_zoom.insert(host, level);
            }
        });
    }

    fn is_dark_site(&self, url: &str) -> bool {
        crate::prefs::with(|p| {
            p.dark_sites
                .iter()
                .any(|s| crate::prefs::url_on_site(url, s))
        })
    }

    /// Settings › or the command bar: dsurf's dark mode on or off for the
    /// tab's site, at once in every open tab of the site.
    pub(super) fn toggle_dark_site(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        tab: TabId,
    ) {
        let Ok(url) = engine.tab_state(tab).map(|s| s.current().url.clone()) else {
            return;
        };
        if !(url.starts_with("https://") || url.starts_with("http://")) {
            self.toast(engine, window, "Dark mode works on web pages");
            return;
        }
        let host = crate::prefs::site_host(&url);
        let on = crate::prefs::update(|p| {
            if let Some(i) = p.dark_sites.iter().position(|s| *s == host) {
                p.dark_sites.remove(i);
                false
            } else {
                p.dark_sites.push(host.clone());
                true
            }
        });
        let tabs: Vec<TabId> = self.windows.values().flat_map(Model::all_tabs).collect();
        for t in tabs {
            if engine
                .tab_state(t)
                .is_ok_and(|s| crate::prefs::url_on_site(&s.current().url, &host))
            {
                self.page_js(engine, t, if on { DARK_JS } else { UNDARK_JS });
            }
        }
        let msg = if on {
            format!("Dark mode on for {host}")
        } else {
            format!("Dark mode off for {host}")
        };
        self.toast(engine, window, &msg);
        self.refresh_settings(engine);
    }

    /// Run a short script in a page (answer not needed).
    pub(super) fn page_js(&self, engine: &mut WebEngine, tab: TabId, js: &str) {
        let _ = engine.devtools_call(tab, "Runtime.evaluate", json!({"expression": js}));
    }
}

/// Written once cookies were cleared at exit; missing at the next start
/// (dsurf closed another way) means they are cleared then.
const COOKIES_CLEARED: &str = "cookies-cleared";

/// How long closing waits for the cookies to go.
const CLEAR_WAIT_MS: u64 = 2500;

impl Browser {
    /// Regular windows (not the agent's, private or little ones).
    fn regular_windows(&self) -> Vec<WindowId> {
        self.windows
            .keys()
            .copied()
            .filter(|w| {
                Some(*w) != self.mcp_window
                    && !self.private_windows.contains(w)
                    && !self.little.contains(w)
            })
            .collect()
    }

    /// One loaded web tab per profile (its view reaches the profile's
    /// cookies).
    fn cookie_tabs(&self, engine: &WebEngine) -> Vec<TabId> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for w in self.regular_windows() {
            for t in self.windows[&w].all_tabs() {
                if let Ok(s) = engine.tab_state(t)
                    && s.lifecycle != Lifecycle::Discarded
                    && engine.ui_tab_page(t).is_none()
                    && seen.insert(s.profile)
                {
                    out.push(t);
                }
            }
        }
        out
    }

    /// The close button of a window. The last regular window clears the
    /// cookies first when Settings › Privacy asks for it.
    pub(super) fn close_window_clearing(&mut self, engine: &mut WebEngine, window: WindowId) {
        let last = self.regular_windows() == [window];
        if !last || !crate::prefs::with(|p| p.clear_cookies_on_exit) {
            engine.window_close_anyway(window);
            return;
        }
        let tabs = self.cookie_tabs(engine);
        if tabs.is_empty() {
            engine.window_close_anyway(window);
            return;
        }
        let keep = crate::prefs::with(|p| p.keep_cookies.clone());
        let left = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(tabs.len()));
        for t in tabs {
            let left = left.clone();
            let _ = engine.clear_cookies(t, keep.clone(), move |n| {
                log(&format!("dsurf: cleared {n} cookies"));
                if left.fetch_sub(1, Ordering::SeqCst) == 1 {
                    if let Some(root) = crate::profile_root() {
                        let _ = std::fs::write(root.join(COOKIES_CLEARED), "1");
                    }
                    dsurf_engine_tauri::post_ui(move || {
                        on_command(window, json!({"cmd": "window_close_now"}).to_string());
                    });
                }
            });
        }
        dsurf_engine_tauri::post_ui_delayed(CLEAR_WAIT_MS, move || {
            on_command(window, json!({"cmd": "window_close_now"}).to_string());
        });
    }

    /// Start: if dsurf last closed without clearing (Alt+F4, shutdown,
    /// crash), clear now, once a page view is up.
    pub(super) fn clear_cookies_missed(&mut self, engine: &mut WebEngine) {
        if !crate::prefs::with(|p| p.clear_cookies_on_exit) {
            return;
        }
        let Some(root) = crate::profile_root() else {
            return;
        };
        let marker = root.join(COOKIES_CLEARED);
        if std::fs::remove_file(&marker).is_ok() {
            return;
        }
        let keep = crate::prefs::with(|p| p.keep_cookies.clone());
        for t in self.cookie_tabs(engine) {
            let _ = engine.clear_cookies(t, keep.clone(), |n| {
                log(&format!("dsurf: cleared {n} cookies left from last time"));
            });
        }
    }
}

impl Browser {
    /// An open tab (regular windows) already showing `url`.
    pub(super) fn open_twin(&self, engine: &WebEngine, url: &str) -> Option<TabId> {
        let key = |u: &str| {
            u.split('#')
                .next()
                .unwrap_or(u)
                .trim_end_matches('/')
                .to_ascii_lowercase()
        };
        let want = key(url);
        if !(want.starts_with("https://") || want.starts_with("http://")) {
            return None;
        }
        self.regular_windows().into_iter().find_map(|w| {
            self.windows[&w].all_tabs().into_iter().find(|t| {
                engine
                    .tab_state(*t)
                    .is_ok_and(|s| key(&s.current().url) == want)
            })
        })
    }

    /// The page just opened in `new` is open in `old` too: offer to go
    /// there instead (Chrome's "Switch to this tab").
    pub(super) fn offer_twin(
        &mut self,
        engine: &WebEngine,
        window: WindowId,
        new: TabId,
        old: TabId,
    ) {
        self.toast_choice(
            engine,
            window,
            "This page is already open in another tab.",
            (
                "Switch to it",
                "twin_switch",
                json!({"tab": new.0, "to": old.0}),
            ),
            ("Keep both", "noop", json!({})),
            8000,
        );
    }
}
