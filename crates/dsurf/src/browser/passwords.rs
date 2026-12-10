//! Passwords: offer to save a login when a sign-in form is sent, fill it
//! later with trusted keyboard input (the password never appears in page
//! script dsurf runs), and list / remove / import them in Settings ›
//! Passwords. Storage is [`crate::vault`] (OS keychain), one login per site.

use dsurf_engine::{Engine, TabId, WindowId};
use dsurf_engine_tauri::WebEngine;
use dsurf_tabs::omnibox;
use serde_json::{Value, json};

use super::Browser;
use crate::prefs;

/// Watches the page for a sign-in being sent and reports (username,
/// password) through a `_dsurf_pw` popup. Returns whether the page has a
/// visible password field.
pub(super) const PW_WATCH: &str = r#"(() => {
  const vis = (i) => i.offsetParent !== null;
  const userOf = (pw) => {
    const scope = pw.form || document;
    const f = [...scope.querySelectorAll('input')].filter((i) => /^(text|email|tel|)$/i.test(i.type) && vis(i) && (i.compareDocumentPosition(pw) & Node.DOCUMENT_POSITION_FOLLOWING));
    return f[f.length - 1] || null;
  };
  if (!window.__dsurfPw) {
    window.__dsurfPw = 1;
    let last = 0;
    const grab = (root) => {
      const pw = [...(root || document).querySelectorAll('input[type=password]')].find((p) => p.value);
      if (!pw || Date.now() - last < 1500) return;
      last = Date.now();
      const u = userOf(pw);
      window.open('https://pw.dsurf.invalid/#' + encodeURIComponent(JSON.stringify({ u: u ? u.value : '', p: pw.value })), '_dsurf_pw');
    };
    document.addEventListener('submit', (e) => grab(e.target), true);
    document.addEventListener('click', (e) => {
      const b = e.target.closest && e.target.closest('button, input[type=submit], [role=button]');
      if (b && (b.type === 'submit' || /log\s?in|sign\s?in|continue|next|submit|enter/i.test(b.textContent || b.value || ''))) grab(b.form || document);
    }, true);
    document.addEventListener('keydown', (e) => { if (e.key === 'Enter' && e.target && e.target.type === 'password') grab(e.target.form || document); }, true);
    window.__dsurfPwFocus = (which) => {
      const pw = [...document.querySelectorAll('input[type=password]')].find(vis);
      if (!pw) return false;
      const t = which === 'user' ? userOf(pw) : pw;
      if (!t) return false;
      t.focus();
      if (t.select) t.select();
      return true;
    };
    // Typing needs keyboard focus, which a background window lacks: then
    // set the value the way a framework sees it (native setter + events).
    window.__dsurfPwSet = (which, value) => {
      const pw = [...document.querySelectorAll('input[type=password]')].find(vis);
      const t = pw && (which === 'user' ? userOf(pw) : pw);
      if (!t) return false;
      if (t.value === value) return true;
      const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
      set.call(t, value);
      t.dispatchEvent(new Event('input', { bubbles: true }));
      t.dispatchEvent(new Event('change', { bubbles: true }));
      return t.value === value;
    };
  }
  return [...document.querySelectorAll('input[type=password]')].some(vis);
})()"#;

/// A login the page just sent, waiting for the user's answer.
pub(super) struct Offer {
    pub site: String,
    pub user: String,
    pub pass: String,
    pub update: bool,
}

fn site_of(url: &str) -> Option<String> {
    let lower = url.to_ascii_lowercase();
    let ok = lower.starts_with("https://")
        || lower.starts_with("http://localhost")
        || lower.starts_with("http://127.0.0.1");
    ok.then(|| omnibox::host_of(url).map(|h| h.trim_start_matches("www.").to_ascii_lowercase()))
        .flatten()
        .filter(|h| !h.is_empty())
}

/// Parse a password-manager CSV export (Chrome, Edge, Firefox, Bitwarden,
/// 1Password…): columns found by header name.
pub(crate) fn parse_csv(text: &str) -> Vec<(String, String, String)> {
    let rows = csv_rows(text);
    let Some(head) = rows.first() else {
        return Vec::new();
    };
    let col = |names: &[&str]| {
        head.iter()
            .position(|h| names.iter().any(|n| h.trim().eq_ignore_ascii_case(n)))
    };
    let (Some(url), Some(user), Some(pass)) = (
        col(&[
            "url",
            "origin",
            "login_uri",
            "website",
            "web site",
            "hostname",
        ]),
        col(&["username", "login_username", "user", "login", "email"]),
        col(&["password", "login_password"]),
    ) else {
        return Vec::new();
    };
    rows.iter()
        .skip(1)
        .filter_map(|r| {
            let u = r.get(url)?.trim();
            let full = if u.contains("://") {
                u.to_owned()
            } else {
                format!("https://{u}")
            };
            let site = omnibox::host_of(&full)?
                .trim_start_matches("www.")
                .to_ascii_lowercase();
            let p = r.get(pass)?.to_owned();
            (!site.is_empty() && !p.is_empty())
                .then(|| (site, r.get(user).cloned().unwrap_or_default(), p))
        })
        .collect()
}

fn csv_rows(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = chars.next() {
        match (c, quoted) {
            ('"', true) if chars.peek() == Some(&'"') => {
                cell.push('"');
                chars.next();
            }
            ('"', true) => quoted = false,
            ('"', false) if cell.is_empty() => quoted = true,
            (',', false) => row.push(std::mem::take(&mut cell)),
            ('\r', false) => {}
            ('\n', false) => {
                row.push(std::mem::take(&mut cell));
                if row.iter().any(|c| !c.is_empty()) {
                    rows.push(std::mem::take(&mut row));
                } else {
                    row.clear();
                }
            }
            _ => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

impl Browser {
    /// The page sent a sign-in (`payload` comes from the page: untrusted).
    pub(super) fn on_password_sent(&mut self, engine: &mut WebEngine, tab: TabId, payload: &str) {
        let Some(window) = self.window_of(tab) else {
            return;
        };
        if !prefs::get().passwords_offer
            || self.private_windows.contains(&window)
            || Some(window) == self.mcp_window
            || self.mcp_tabs.contains(&tab)
        {
            return;
        }
        let Some(site) = engine
            .tab_state(tab)
            .ok()
            .and_then(|s| site_of(&s.current().url))
        else {
            return;
        };
        if prefs::get().passwords_never.contains(&site) {
            return;
        }
        let Some(frag) = payload.split_once('#').map(|(_, f)| f) else {
            return;
        };
        let json = url::form_urlencoded::parse(format!("v={frag}").as_bytes())
            .next()
            .map(|(_, v)| v.into_owned())
            .unwrap_or_default();
        let Ok(v) = serde_json::from_str::<Value>(&json) else {
            return;
        };
        let user: String = v["u"].as_str().unwrap_or("").chars().take(200).collect();
        let pass = v["p"].as_str().unwrap_or("");
        if pass.is_empty() || pass.len() > 512 {
            return;
        }
        let saved = crate::vault::get(&site);
        if saved.as_ref().is_some_and(|(u, p)| *u == user && p == pass) {
            return;
        }
        self.pw_offer.insert(
            window,
            Offer {
                site,
                update: saved.is_some(),
                user,
                pass: pass.to_owned(),
            },
        );
        self.dirty.insert(window);
    }

    /// Page finished loading: watch for sign-ins, and note whether a
    /// saved login could be filled here.
    pub(super) fn watch_passwords(&mut self, engine: &mut WebEngine, tab: TabId) {
        self.pw_fill.remove(&tab);
        let Some(window) = self.window_of(tab) else {
            return;
        };
        if self.private_windows.contains(&window) || engine.ui_tab_page(tab).is_some() {
            return;
        }
        if engine
            .tab_state(tab)
            .ok()
            .and_then(|s| site_of(&s.current().url))
            .is_none()
        {
            return;
        }
        if let Ok(call) = engine.devtools_call(
            tab,
            "Runtime.evaluate",
            json!({"expression": PW_WATCH, "returnByValue": true}),
        ) {
            self.pw_calls.insert(call, tab);
        }
    }

    pub(super) fn on_password_probe(
        &mut self,
        engine: &WebEngine,
        tab: TabId,
        result: Option<Value>,
    ) {
        let has_field = result.is_some_and(|v| v["result"]["value"] == true);
        let site = engine
            .tab_state(tab)
            .ok()
            .and_then(|s| site_of(&s.current().url));
        if let Some(site) = site.filter(|s| has_field && crate::vault::username(s).is_some()) {
            self.pw_fill.insert(tab, site);
            if let Some(w) = self.window_of(tab) {
                self.dirty.insert(w);
            }
        }
    }

    /// State JSON for the sidebar cards.
    pub(super) fn password_state(&self, window: WindowId, active: Option<TabId>) -> Value {
        json!({
            "offer": self.pw_offer.get(&window).map(|o| json!({"site": o.site, "user": o.user, "update": o.update})),
            "fill": active.and_then(|t| self.pw_fill.get(&t)).map(|site| json!({
                "site": site, "user": crate::vault::username(site).unwrap_or_default(),
            })),
        })
    }

    fn push_passwords(&self, engine: &WebEngine, window: WindowId) {
        let list: Vec<Value> = crate::vault::list()
            .into_iter()
            .map(|(site, user)| json!({"site": site, "user": user}))
            .collect();
        engine.dock_execute(
            window,
            &format!(
                "window.dsurf && dsurf.passwords && dsurf.passwords({})",
                json!(list)
            ),
        );
    }

    pub(super) fn run_passwords(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        cmd: &str,
        v: &Value,
        tab: Option<TabId>,
    ) -> Option<bool> {
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
        Some(match cmd {
            "pw_save" => {
                if let Some(o) = self.pw_offer.remove(&window) {
                    match crate::vault::save(&o.site, &o.user, &o.pass) {
                        Ok(()) => {
                            self.toast(engine, window, &format!("Saved your login for {}", o.site))
                        }
                        Err(e) => self.toast(engine, window, &format!("Not saved: {e}")),
                    }
                }
                self.dirty.insert(window);
                false
            }
            "pw_never" => {
                if let Some(o) = self.pw_offer.remove(&window) {
                    prefs::update(|p| {
                        if !p.passwords_never.contains(&o.site) {
                            p.passwords_never.push(o.site.clone());
                        }
                    });
                    self.toast(
                        engine,
                        window,
                        &format!("dsurf won't offer to save logins for {}", o.site),
                    );
                }
                self.dirty.insert(window);
                false
            }
            "pw_dismiss" => {
                self.pw_offer.remove(&window);
                self.dirty.insert(window);
                false
            }
            "pw_fill_dismiss" => {
                if let Some(t) = tab {
                    self.pw_fill.remove(&t);
                }
                self.dirty.insert(window);
                false
            }
            "pw_fill" => {
                let Some(t) = tab else { return Some(false) };
                let Some(site) = self.pw_fill.remove(&t) else {
                    return Some(false);
                };
                // The site is checked again against the page now in the tab.
                let now = engine
                    .tab_state(t)
                    .ok()
                    .and_then(|st| site_of(&st.current().url));
                if now.as_deref() != Some(site.as_str()) {
                    return Some(false);
                }
                let Some((user, pass)) = crate::vault::get(&site) else {
                    self.toast(engine, window, "The saved login is not available");
                    return Some(false);
                };
                engine.focus_tab(t);
                std::thread::spawn(move || {
                    let focus = |which: &str| {
                        crate::control::cdp(
                            t,
                            "Runtime.evaluate",
                            json!({"expression": format!("window.__dsurfPwFocus && window.__dsurfPwFocus('{which}')"), "returnByValue": true}),
                        )
                        .is_ok_and(|v| v["result"]["value"] == true)
                    };
                    let insert = |text: &str| {
                        crate::control::cdp(t, "Input.insertText", json!({ "text": text })).is_ok()
                    };
                    let ensure = |which: &str, text: &str| {
                        let arg = serde_json::to_string(text).unwrap_or_default();
                        let _ = crate::control::cdp(
                            t,
                            "Runtime.evaluate",
                            json!({"expression": format!("window.__dsurfPwSet && window.__dsurfPwSet('{which}', {arg})"), "returnByValue": true}),
                        );
                    };
                    if !user.is_empty() && focus("user") {
                        insert(&user);
                        ensure("user", &user);
                    }
                    if focus("pass") {
                        insert(&pass);
                        ensure("pass", &pass);
                    }
                });
                self.dirty.insert(window);
                false
            }
            "passwords_list" => {
                self.push_passwords(engine, window);
                false
            }
            "password_remove" => {
                crate::vault::forget(&s("site"));
                self.push_passwords(engine, window);
                false
            }
            "password_never_remove" => {
                let site = s("site");
                prefs::update(|p| p.passwords_never.retain(|x| *x != site));
                self.refresh_settings(engine);
                false
            }
            "passwords_import" => {
                let rows = parse_csv(&s("text"));
                let mut n = 0;
                for (site, user, pass) in &rows {
                    if crate::vault::save(site, user, pass).is_ok() {
                        n += 1;
                    }
                }
                let msg = if rows.is_empty() {
                    "No logins found in that file (expects url, username and password columns)"
                        .to_owned()
                } else {
                    format!("Imported {n} login{}", if n == 1 { "" } else { "s" })
                };
                self.toast(engine, window, &msg);
                self.push_passwords(engine, window);
                false
            }
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::parse_csv;

    #[test]
    fn chrome_and_firefox_exports() {
        let chrome = "name,url,username,password,note\r\nex,https://www.example.com/login,me@x.io,\"p,a\"\"ss\",\r\n";
        assert_eq!(
            parse_csv(chrome),
            vec![("example.com".into(), "me@x.io".into(), "p,a\"ss".into())]
        );
        let firefox = "\"url\",\"username\",\"password\",\"httpRealm\"\n\"https://a.test\",\"u\",\"pw\",\"\"\n";
        assert_eq!(
            parse_csv(firefox),
            vec![("a.test".into(), "u".into(), "pw".into())]
        );
        let bitwarden = "folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp\n,,login,B,,,0,https://b.test/,bu,bp,\n";
        assert_eq!(
            parse_csv(bitwarden),
            vec![("b.test".into(), "bu".into(), "bp".into())]
        );
        assert!(parse_csv("a,b\n1,2\n").is_empty());
    }
}
