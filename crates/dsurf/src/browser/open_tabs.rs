//! Looking after open tabs: calls in progress (marked, and asked about
//! before their tab or window closes), the Open Tabs list in Settings
//! (memory and last use, unload or close what the user picks), the
//! reminder about tabs unused for a week, and pinned tabs that stay on
//! their site. Nothing here closes or unloads a tab by itself.

use super::*;

/// A tab unused for this long is one the reminder counts.
const STALE_SECS: u64 = 7 * 86_400;

/// The reminder needs at least this many of them…
const STALE_MIN: usize = 3;

/// …and comes at most this often.
const TIP_EVERY_SECS: u64 = 3 * 86_400;

/// How long the "you are in a call" question stays.
const ASK_MS: u32 = 15_000;

/// Runs in a pinned tab: a plain click on a link to another site opens in
/// a new tab. Only real links count (buttons and scripts, so most sign-ins,
/// are left alone), and links that look like signing in stay in the tab.
const PIN_JS: &str = r"(() => {
  window.__dsurfPin = __HOST__;
  if (window.__dsurfPinOn) return;
  window.__dsurfPinOn = 1;
  const open = window.open.bind(window);
  const base = (h) => {
    const p = h.split('.');
    if (p.length < 3 || /^[\d.]+$/.test(h)) return h;
    const two = p[p.length - 1].length === 2 && /^(co|com|net|org|gov|edu|ac|or|ne|go|gob|gen|firm)$/.test(p[p.length - 2]);
    return p.slice(two ? -3 : -2).join('.');
  };
  addEventListener('click', (e) => {
    const home = window.__dsurfPin;
    if (!home || !e.isTrusted || e.defaultPrevented || e.button || e.ctrlKey || e.shiftKey || e.altKey || e.metaKey) return;
    const a = e.composedPath().find((n) => n.tagName === 'A' && n.href);
    if (!a || a.hasAttribute('download') || (a.target && a.target !== '_self')) return;
    let u;
    try { u = new URL(a.href); } catch { return; }
    if (!/^https?:$/.test(u.protocol)) return;
    const to = base(u.hostname);
    if (to === base(home) || to === base(location.hostname)) return;
    if (/(^|[^a-z])(log-?(in|out)|sign-?(in|on|out|up)|sso|o?auth2?|saml2?|accounts?|idp|adfs)([^a-z]|$)/i.test(u.hostname + u.pathname)) return;
    e.preventDefault();
    open(u.href, '_dsurf_pinlink');
  });
})()";

impl Browser {
    // ------------------------------------------------------------ calls

    /// A page said it is in a call (`#1`) or no longer (`#0`).
    pub(super) fn on_call_message(&mut self, engine: &mut WebEngine, tab: TabId, payload: &str) {
        let on = payload.ends_with("#1");
        let before = engine.is_in_call(tab);
        engine.set_in_call(tab, on);
        if before != on {
            log(&format!("dsurf: tab {} in a call: {on}", tab.0));
            self.mark(tab);
        }
    }

    /// Ask before `cmd` ends a call. In compact mode the sidebar, which
    /// shows the question, comes out first.
    fn ask_call(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        text: &str,
        label: &str,
        cmd: &str,
        args: Value,
    ) {
        if self.windows.get(&window).is_some_and(|m| m.compact) && self.peeking.insert(window) {
            engine.animate_sidebar_width(window, sidebar_width());
            self.dirty.insert(window);
        }
        self.toast_choice(
            engine,
            window,
            text,
            ("Stay", "call_stay", json!({})),
            (label, cmd, args),
            ASK_MS,
        );
    }

    /// Closing `tab` would end a call: ask instead. True when it asked.
    pub(super) fn call_holds_tab(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        tab: TabId,
    ) -> bool {
        if !engine.is_in_call(tab) {
            return false;
        }
        self.ask_call(
            engine,
            window,
            "This tab is in a call, or using your microphone or camera",
            "Close it",
            "close_tab",
            json!({"tab": tab.0, "sure": true}),
        );
        true
    }

    /// Closing `window` would end a call: ask instead. True when it asked.
    pub(super) fn call_holds_window(&mut self, engine: &mut WebEngine, window: WindowId) -> bool {
        let calling = self
            .windows
            .get(&window)
            .is_some_and(|m| m.all_tabs().iter().any(|t| engine.is_in_call(*t)));
        if calling {
            self.ask_call(
                engine,
                window,
                "A tab in this window is in a call, or using your microphone or camera",
                "Close window",
                "window_close_sure",
                json!({}),
            );
        }
        calling
    }

    /// `cmd` quits dsurf, which would end a call: ask instead.
    pub(super) fn call_holds_quit(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        cmd: &str,
    ) -> bool {
        let calling = self
            .windows
            .values()
            .flat_map(Model::all_tabs)
            .any(|t| engine.is_in_call(t));
        if calling {
            self.ask_call(
                engine,
                window,
                "A tab is in a call, or using your microphone or camera",
                "Quit dsurf",
                cmd,
                json!({"sure": true}),
            );
        }
        calling
    }

    // -------------------------------------------------------- open tabs

    /// Windows whose tabs are the user's own (not the agent's, not private).
    fn own_windows(&self) -> impl Iterator<Item = (WindowId, &Model)> {
        self.windows
            .iter()
            .filter(|(w, _)| Some(**w) != self.mcp_window && !self.private_windows.contains(*w))
            .map(|(w, m)| (*w, m))
    }

    /// Settings › Open Tabs: every tab with its memory and last use.
    fn push_tab_list(&self, engine: &WebEngine, window: WindowId) {
        let now = now_secs();
        let mut list = Vec::new();
        let cpu = engine.tab_cpu();
        for (w, m) in self.own_windows() {
            let visible = m.visible();
            for t in m.all_tabs() {
                if engine.ui_tab_page(t).is_some() {
                    continue;
                }
                let space = m
                    .workspaces
                    .iter()
                    .find(|s| s.ordered().any(|x| x == t))
                    .map_or("Essentials", |s| s.name.as_str());
                let loose = m.workspaces.iter().any(|s| s.tabs.contains(&t));
                let seen = self.meta.get(&t).map_or(0, |x| x.last_seen);
                let mut j = self.tab_json(engine, t);
                j["window"] = json!(w.0);
                j["space"] = json!(space);
                j["loose"] = json!(loose);
                j["cpu"] = json!(cpu.get(&t));
                j["visible"] = json!(visible.contains(&t));
                j["idle"] = json!(if seen == 0 || visible.contains(&t) {
                    0
                } else {
                    now.saturating_sub(seen)
                });
                list.push(j);
            }
        }
        engine.dock_execute(
            window,
            &format!(
                "window.dsurf && dsurf.tabList && dsurf.tabList({})",
                json!(list)
            ),
        );
    }

    /// Loose tabs nobody looked at for a week.
    fn stale_tabs(&self, engine: &WebEngine) -> Vec<TabId> {
        let cutoff = now_secs().saturating_sub(STALE_SECS);
        self.own_windows()
            .flat_map(|(_, m)| {
                let visible = m.visible();
                m.workspaces
                    .iter()
                    .flat_map(|w| w.tabs.clone())
                    .filter(move |t| !visible.contains(t))
            })
            .filter(|t| !self.playing.contains(t) && !engine.is_in_call(*t))
            .filter(|t| {
                self.meta
                    .get(t)
                    .is_some_and(|x| x.last_seen > 0 && x.last_seen < cutoff)
            })
            .collect()
    }

    /// Now and then, while dsurf is in front: "5 tabs unused for a week".
    pub(super) fn stale_tip(&mut self, engine: &mut WebEngine) {
        let due = crate::prefs::with(|p| {
            p.stale_tip && now_secs().saturating_sub(p.stale_tip_at) > TIP_EVERY_SECS
        });
        if !due {
            return;
        }
        let Some(window) = self
            .own_windows()
            .map(|(w, _)| w)
            .find(|w| engine.window_focused(*w))
        else {
            return;
        };
        let n = self.stale_tabs(engine).len();
        if n < STALE_MIN {
            return;
        }
        crate::prefs::update(|p| p.stale_tip_at = now_secs());
        self.toast_choice(
            engine,
            window,
            &format!("{n} tabs not used for a week"),
            ("Review", "open_tabs_page", json!({})),
            (
                "Don't remind me",
                "pref_set",
                json!({"patch": {"stale_tip": false}}),
            ),
            ASK_MS,
        );
    }

    /// Tab ids of a command's `tabs` list that are the user's own.
    fn tabs_arg(&self, v: &Value) -> Vec<TabId> {
        let own: HashSet<TabId> = self.own_windows().flat_map(|(_, m)| m.all_tabs()).collect();
        v.get("tabs")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_u64)
            .map(TabId)
            .filter(|t| own.contains(t))
            .collect()
    }

    // ------------------------------------------------------ pinned tabs

    /// Set up (or take down) the link guard of `tab`'s page.
    pub(super) fn pin_guard(&self, engine: &mut WebEngine, tab: TabId) {
        let home = self
            .windows
            .values()
            .find_map(|m| m.pinned_urls.get(&tab))
            .filter(|_| crate::prefs::with(|p| p.pinned_links_out))
            .and_then(|u| omnibox::host_of(u));
        let js = match home {
            Some(h) => PIN_JS.replace("__HOST__", &json!(h).to_string()),
            None => "window.__dsurfPin = null".to_owned(),
        };
        self.page_js(engine, tab, &js);
    }

    /// The setting changed: every pinned tab's page follows at once.
    pub(super) fn pin_guard_all(&self, engine: &mut WebEngine) {
        let tabs: Vec<TabId> = self
            .windows
            .values()
            .flat_map(|m| m.pinned_urls.keys().copied())
            .collect();
        for t in tabs {
            self.pin_guard(engine, t);
        }
    }

    /// A pinned tab handed over a link to another site.
    pub(super) fn on_pin_link(&mut self, engine: &mut WebEngine, tab: TabId, url: &str) {
        let Some(window) = self.window_of(tab) else {
            return;
        };
        let pinned = self
            .windows
            .get(&window)
            .is_some_and(|m| m.pinned_urls.contains_key(&tab));
        if !pinned || !(url.starts_with("https://") || url.starts_with("http://")) {
            return;
        }
        if let Some(new) = self.open_tab(engine, window, url, false) {
            self.openers.insert(new, tab);
        }
    }

    /// `None` = not one of these commands.
    pub(super) fn run_open_tabs(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        cmd: &str,
        v: &Value,
    ) -> Option<bool> {
        Some(match cmd {
            "call_stay" => false,
            "open_tabs_page" => {
                self.panel_pane = "opentabs".to_owned();
                if self.page_open(engine, window, "settings.html") {
                    self.push_settings(engine, window);
                }
                self.open_page_tab(engine, window, "settings.html");
                false
            }
            "tab_list" => {
                self.push_tab_list(engine, window);
                false
            }
            "tabs_unload" => {
                let mut n = 0;
                for t in self.tabs_arg(v) {
                    let shown = self.windows.values().any(|m| m.visible().contains(&t));
                    if shown || engine.is_in_call(t) {
                        continue;
                    }
                    if engine.set_lifecycle(t, Lifecycle::Discarded).is_ok() {
                        n += 1;
                    }
                    self.mark(t);
                }
                let msg = match n {
                    0 => "Nothing to unload: the tab is on screen or in a call".to_owned(),
                    1 => "Unloaded 1 tab; it reloads when you open it".to_owned(),
                    n => format!("Unloaded {n} tabs; they reload when you open them"),
                };
                self.toast(engine, window, &msg);
                self.push_tab_list(engine, window);
                true
            }
            "tabs_close" => {
                let mut n = 0;
                for t in self.tabs_arg(v) {
                    if !engine.is_in_call(t) {
                        self.close_tab(engine, t);
                        n += 1;
                    }
                }
                let msg = match n {
                    0 => "Nothing closed: the tab is in a call".to_owned(),
                    1 => "Closed 1 tab (Ctrl+Shift+T brings it back)".to_owned(),
                    n => format!("Closed {n} tabs (Ctrl+Shift+T brings them back)"),
                };
                self.toast(engine, window, &msg);
                self.push_tab_list(engine, window);
                true
            }
            _ => return None,
        })
    }
}

/// Selftest: how many tabs the week-old reminder would count.
#[cfg(windows)]
pub fn stale_count() -> usize {
    ENGINE.with(|e| {
        let e = e.borrow();
        let Some(engine) = e.as_ref() else { return 0 };
        BROWSER.with(|b| {
            b.borrow()
                .as_ref()
                .map_or(0, |b| b.stale_tabs(engine).len())
        })
    })
}
