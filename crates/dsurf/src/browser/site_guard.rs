//! What happens when the guard holds a page load back (see `guard.rs`): a
//! dsurf page explains why and asks. Also "Forget this site".

use super::*;

/// A load the guard held back, waiting for an answer.
#[derive(Debug, Clone)]
pub(super) struct Held {
    /// The tab that wanted the page.
    tab: TabId,
    url: String,
    /// "danger", "look:<the real site>" or "http".
    reason: String,
    /// That tab has no page yet: "Go back" closes it.
    empty: bool,
}

/// A site's stored data (its cookies go through the cookie manager, which
/// also knows those of the parent domain).
const SITE_STORAGE: &str =
    "file_systems,indexeddb,local_storage,shader_cache,websql,service_workers,cache_storage";

/// What `forget_site` keeps no trace of.
const FORGET_JS: &str = "try { localStorage.clear(); sessionStorage.clear(); } catch {}";

/// The same address, `http` or `https`.
fn same_page(a: &str, b: &str) -> bool {
    let bare = |u: &str| {
        u.trim_start_matches("https://")
            .trim_start_matches("http://")
            .to_owned()
    };
    bare(a) == bare(b)
}

impl Browser {
    pub(super) fn on_held(
        &mut self,
        engine: &mut WebEngine,
        tab: TabId,
        url: String,
        reason: String,
    ) {
        log(&format!(
            "dsurf guard: held a page ({})",
            reason.split(':').next().unwrap_or("")
        ));
        if let Some(m) = self.meta.get_mut(&tab) {
            m.loading = false;
        }
        let Some(window) = self.window_of(tab).or_else(|| self.user_window()) else {
            return;
        };
        let agent = Some(window) == self.mcp_window;
        if agent && reason == "danger" {
            // Nobody to ask: the page stays closed.
            return;
        }
        // An address you have been to before is no disguise.
        let key = self.win_profile(window);
        let host = omnibox::host_of(&url).unwrap_or("").to_owned();
        let known =
            reason.starts_with("look:") && self.stores.get(&key).history.host_visits(&host) >= 2;
        if agent || known {
            self.held_go(engine, tab, &url, &reason);
            return;
        }
        // One page asks per tab: a second try replaces the first.
        let old: Vec<TabId> = self
            .held
            .iter()
            .filter(|(_, h)| h.tab == tab)
            .map(|(t, _)| *t)
            .collect();
        for t in old {
            self.held.remove(&t);
            self.drop_page_tab(engine, t);
        }
        let empty = engine
            .tab_state(tab)
            .is_ok_and(|s| s.history.len() <= 1 && same_page(&s.current().url, &url));
        let front = self
            .windows
            .get(&window)
            .is_none_or(|m| m.active() == Some(tab) || self.window_of(tab).is_none());
        let page = format!(
            "{}/warn.html?w={}&tab=1",
            dsurf_engine_tauri::ui_origin(),
            window.0
        );
        let Ok(t) = engine.open_tab(
            window,
            &page,
            TabOptions {
                background: true,
                ui: true,
                ..Default::default()
            },
        ) else {
            return;
        };
        self.meta.insert(t, Meta::default());
        self.page_tabs.insert(t);
        self.held.insert(
            t,
            Held {
                tab,
                url,
                reason,
                empty,
            },
        );
        if let Some(m) = self.windows.get_mut(&window) {
            m.add_tab(t, !front);
        }
        self.apply(engine, window);
        if front {
            engine.focus_tab_soon(t);
        }
        self.dirty.insert(window);
    }

    /// Load the held page after all.
    fn held_go(&mut self, engine: &mut WebEngine, tab: TabId, url: &str, reason: &str) {
        if reason == "http" {
            crate::guard::allow_http(url);
        } else {
            crate::guard::allow(url);
        }
        let _ = engine.navigate(tab, url);
    }

    /// A dsurf page tab leaves without a trace (not "recently closed").
    fn drop_page_tab(&mut self, engine: &mut WebEngine, t: TabId) {
        if let Some(w) = self.window_of(t) {
            if let Some(m) = self.windows.get_mut(&w) {
                m.remove_tab(t);
            }
            self.dirty.insert(w);
        }
        self.meta.remove(&t);
        self.page_tabs.remove(&t);
        let _ = engine.close_tab(t);
    }

    fn push_held(&self, engine: &WebEngine, window: WindowId) {
        for (t, h) in &self.held {
            if self.window_of(*t) != Some(window) {
                continue;
            }
            let (kind, real) = h.reason.split_once(':').unwrap_or((&h.reason, ""));
            let data = json!({
                "id": t.0, "url": h.url, "kind": kind, "real": real,
                "host": omnibox::host_of(&h.url).unwrap_or(""), "empty": h.empty,
            });
            engine.tab_ui_execute(*t, &format!("window.dsurf && dsurf.held({data})"));
        }
    }

    /// The warning page closed (its X, or "Go back").
    pub(super) fn held_closed(&mut self, engine: &mut WebEngine, t: TabId) {
        let Some(h) = self.held.remove(&t) else {
            return;
        };
        if h.empty {
            let window = self.window_of(h.tab);
            self.drop_page_tab(engine, h.tab);
            if let Some(w) = window {
                self.apply(engine, w);
            }
        } else if engine
            .tab_state(h.tab)
            .is_ok_and(|s| same_page(&s.current().url, &h.url))
        {
            // The tab shows the failed https page: back to the one before.
            let _ = engine.go_back(h.tab);
        }
    }

    /// `None` = not one of these commands.
    pub(super) fn run_site_guard(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        cmd: &str,
        v: &Value,
        tab: Option<TabId>,
    ) -> Option<bool> {
        Some(match cmd {
            "held_ready" => {
                self.push_state(engine, window);
                self.push_held(engine, window);
                false
            }
            "held_go" | "held_back" => {
                let Some(t) = v["id"].as_u64().map(TabId) else {
                    return Some(false);
                };
                if cmd == "held_go" {
                    let Some(h) = self.held.remove(&t) else {
                        return Some(false);
                    };
                    self.held_go(engine, h.tab, &h.url, &h.reason);
                    self.drop_page_tab(engine, t);
                    if let Some(w) = self.window_of(h.tab) {
                        if let Some(m) = self.windows.get_mut(&w) {
                            m.activate(h.tab);
                        }
                        self.apply(engine, w);
                        engine.focus_tab(h.tab);
                    }
                } else {
                    let back = self.held.get(&t).filter(|h| !h.empty).map(|h| h.tab);
                    self.held_closed(engine, t);
                    self.drop_page_tab(engine, t);
                    if let Some(b) = back
                        && let Some(m) = self.windows.get_mut(&window)
                        && m.contains(b)
                    {
                        m.activate(b);
                    }
                    self.apply(engine, window);
                }
                true
            }
            "forget_site" => {
                let Some(host) = tab
                    .and_then(|t| engine.tab_state(t).ok())
                    .map(|s| s.current().url.clone())
                    .filter(|u| u.starts_with("http"))
                    .and_then(|u| omnibox::host_of(&u).map(str::to_ascii_lowercase))
                else {
                    self.toast(engine, window, "Open the site you want to forget first");
                    return Some(false);
                };
                let site = crate::guard::site_of(&host).to_owned();
                self.toast_choice(
                    engine,
                    window,
                    &format!("Forget {site}? This signs you out there and deletes its cookies, stored data, history, permissions and zoom. Bookmarks and saved passwords stay."),
                    ("Keep", "noop", json!({})),
                    ("Forget it", "forget_site_sure", json!({"site": site})),
                    15_000,
                );
                false
            }
            "forget_site_sure" => {
                let site = vs(v, "site");
                if site.is_empty() || !site.contains('.') && site != "localhost" {
                    return Some(false);
                }
                self.forget_site(engine, window, &site);
                false
            }
            // Private DNS is Windows' own setting; WebView2 has no switch.
            "dns_settings" => {
                #[cfg(windows)]
                let _ = std::process::Command::new("explorer.exe")
                    .arg("ms-settings:network-advancedsettings")
                    .spawn();
                false
            }
            "http_site_remove" => {
                let site = vs(v, "site");
                crate::prefs::update(|p| p.http_sites.retain(|s| *s != site));
                self.refresh_settings(engine);
                false
            }
            _ => return None,
        })
    }

    fn forget_site(&mut self, engine: &mut WebEngine, window: WindowId, site: &str) {
        let key = self.win_profile(window);
        // Tabs of the site in this profile: their storage first, and they
        // load again signed out.
        let open: Vec<TabId> = self
            .windows
            .iter()
            .filter(|(w, _)| self.win_profile(**w) == key)
            .flat_map(|(_, m)| m.all_tabs())
            .filter(|t| {
                engine
                    .tab_state(*t)
                    .is_ok_and(|s| crate::prefs::url_on_site(&s.current().url, site))
            })
            .collect();
        for t in &open {
            self.page_js(engine, *t, FORGET_JS);
        }
        let store = self.stores.get(&key);
        let mut hosts: HashSet<String> = [site.to_owned(), format!("www.{site}")].into();
        hosts.extend(
            store
                .history
                .forget_site(site)
                .iter()
                .filter_map(|u| omnibox::host_of(u).map(str::to_ascii_lowercase)),
        );
        for t in &open {
            if let Ok(s) = engine.tab_state(*t) {
                hosts.extend(omnibox::host_of(&s.current().url).map(str::to_ascii_lowercase));
            }
        }
        store.forget_site_text(site);
        store.history_dirty += 1;
        store.save();
        self.forget_site_tools(&key, site);
        crate::prefs::update(|p| {
            let on = |h: &str| h == site || h.ends_with(&format!(".{site}"));
            p.site_zoom.retain(|h, _| !on(h));
            p.dark_sites.retain(|h| !on(h));
            p.http_sites.retain(|h| !on(h));
        });
        let via = open
            .first()
            .copied()
            .or_else(|| self.windows.get(&window).and_then(Model::active));
        if let Some(t) = via {
            for h in &hosts {
                for scheme in ["https", "http"] {
                    let _ = engine.devtools_call(
                        t,
                        "Storage.clearDataForOrigin",
                        json!({"origin": format!("{scheme}://{h}"), "storageTypes": SITE_STORAGE}),
                    );
                }
            }
            engine.forget_site_permissions(t, site);
            let done = open.clone();
            let e = engine.clone();
            let _ = engine.clear_site_cookies(t, site, move |n| {
                log(&format!("dsurf: forgot a site ({n} cookies)"));
                dsurf_engine_tauri::post_ui_delayed(150, move || {
                    for t in done {
                        let _ = e.reload(t, true);
                    }
                });
            });
        }
        self.toast(engine, window, &format!("Forgot {site}"));
        self.refresh_library(engine, window);
        self.refresh_settings(engine);
        self.dirty.insert(window);
    }
}
