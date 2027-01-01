//! Sites your way: a site as an app of its own, your own JavaScript on a
//! site, playback speed, and links of other programs in a little window.

use super::*;

/// Longest script kept for a site.
const MAX_SCRIPT: usize = 100_000;

/// A web address that can go on a command line as it is.
fn app_url(url: &str) -> Option<String> {
    let u = url::Url::parse(url).ok()?;
    let s = u.to_string();
    (matches!(u.scheme(), "http" | "https")
        && u.username().is_empty()
        && u.password().is_none()
        && s.len() < 1500
        && !s
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || "\"'`%^&|<>".contains(c)))
    .then_some(s)
}

/// A name that is a file name on Windows too.
fn file_name(title: &str, url: &str) -> String {
    let t: String = title
        .chars()
        .map(|c| {
            if c.is_control() || "\\/:*?\"<>|".contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    let t: String = t.trim_matches('.').trim().chars().take(50).collect();
    if t.trim().is_empty() {
        omnibox::host_of(url).unwrap_or("Site").to_owned()
    } else {
        t.trim().to_owned()
    }
}

/// A Start menu entry that opens `url` in its own window.
#[cfg(windows)]
fn start_menu_entry(name: &str, url: &str) -> std::result::Result<(), String> {
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile};
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    use windows::core::{HSTRING, Interface as _};

    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = PathBuf::from(std::env::var_os("APPDATA").ok_or("no APPDATA")?)
        .join(r"Microsoft\Windows\Start Menu\Programs\dsurf apps");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let link = dir.join(format!("{name}.lnk"));
    // SAFETY: plain COM calls on the UI thread, which has COM set up.
    let made = || -> windows::core::Result<()> {
        unsafe {
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            l.SetPath(&HSTRING::from(exe.as_os_str()))?;
            l.SetArguments(&HSTRING::from(format!("--app={url}")))?;
            l.SetDescription(&HSTRING::from(format!("{name} in dsurf")))?;
            l.cast::<IPersistFile>()?
                .Save(&HSTRING::from(link.as_os_str()), true)
        }
    };
    made().map_err(|e| e.to_string())
}

#[cfg(not(windows))]
fn start_menu_entry(_name: &str, _url: &str) -> std::result::Result<(), String> {
    Err("only on Windows for now".into())
}

impl Browser {
    /// A site in a window of its own, without tabs around it.
    pub(super) fn open_app(&mut self, engine: &mut WebEngine, url: &str) {
        let Some(url) = app_url(url) else { return };
        if let Some(w) = self.open_little(engine, &url) {
            engine.window_center(w, 1200, 820);
            engine.window_show(w);
        }
    }

    /// Links from other programs. True when they went to little windows.
    pub(super) fn open_outside_little(&mut self, engine: &mut WebEngine, urls: &[String]) -> bool {
        if urls.is_empty()
            || urls.len() > 3
            || !urls.iter().all(|u| u.starts_with("http"))
            || !crate::prefs::with(|p| p.outside_links == "little")
        {
            return false;
        }
        for u in urls {
            if let Some(w) = self.open_little(engine, u) {
                engine.window_show(w);
            }
        }
        true
    }

    /// Your own script for the site runs once its page has loaded.
    pub(super) fn run_site_script(&self, engine: &mut WebEngine, tab: TabId) {
        let Ok(url) = engine.tab_state(tab).map(|s| s.current().url.clone()) else {
            return;
        };
        let Some(js) = crate::prefs::boost_host(&url)
            .and_then(|h| crate::prefs::with(|p| p.site_scripts.get(&h).cloned()))
        else {
            return;
        };
        let _ = engine.devtools_call(tab, "Runtime.evaluate", json!({"expression": js}));
    }

    pub(super) fn run_site_extras(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        cmd: &str,
        v: &Value,
        tab: Option<TabId>,
    ) -> Option<bool> {
        match cmd {
            "site_app" => {
                let state = engine.tab_state(tab?).ok()?;
                let (url, title) = (state.current().url.clone(), state.current().title.clone());
                let Some(url) = app_url(&url) else {
                    self.toast(engine, window, "This page cannot be an app");
                    return Some(false);
                };
                let name = file_name(&title, &url);
                let made = if caught(&format!("app {name}")) {
                    Ok(())
                } else {
                    start_menu_entry(&name, &url)
                };
                match made {
                    Ok(()) => {
                        self.open_app(engine, &url);
                        self.toast(
                            engine,
                            window,
                            &format!("“{name}” is in the Start menu now"),
                        );
                    }
                    Err(e) => self.toast(engine, window, &format!("No app made: {e}")),
                }
            }
            // Only the editor's own page can send this.
            "site_script" => {
                let host = vs(v, "host");
                let js: String = vs(v, "js").chars().take(MAX_SCRIPT).collect();
                if host.is_empty() {
                    return Some(false);
                }
                let gone = js.trim().is_empty();
                crate::prefs::update(|p| {
                    if gone {
                        p.site_scripts.remove(&host);
                    } else {
                        p.site_scripts.insert(host, js);
                    }
                });
                self.toast(
                    engine,
                    window,
                    if gone {
                        "Your script for this site is removed"
                    } else {
                        "Saved. It runs when a page of this site loads"
                    },
                );
            }
            "media_rate" => {
                let rate = v["rate"].as_f64().unwrap_or(1.0).clamp(0.25, 4.0);
                let js = format!(
                    "document.querySelectorAll('audio,video').forEach(x => {{ x.defaultPlaybackRate = {rate}; x.playbackRate = {rate}; }})"
                );
                let _ = engine.devtools_call(tab?, "Runtime.evaluate", json!({"expression": js}));
                self.media_rates.insert(tab?, rate);
                self.dirty.insert(window);
            }
            "nest_folder" => {
                let id = |k: &str| v[k].as_u64().and_then(|n| u32::try_from(n).ok());
                let moved = self
                    .windows
                    .get_mut(&window)?
                    .nest_folder(id("folder")?, id("parent"));
                if !moved {
                    self.toast(engine, window, "That folder cannot go in there");
                }
                self.dirty.insert(window);
                return Some(moved);
            }
            _ => return None,
        }
        Some(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_plain_address_goes_into_a_shortcut() {
        assert_eq!(
            app_url("https://mail.test/a?b=1").as_deref(),
            Some("https://mail.test/a?b=1")
        );
        for no in [
            "javascript:alert(1)",
            "file:///c:/x",
            "https://me:pw@a.test/",
            "https://a.test/?a=1&calc",
            "https://a.test/%PATH%",
        ] {
            assert_eq!(app_url(no), None, "{no}");
        }
        assert_eq!(file_name("In/box: me?", "https://a.test/"), "In box me");
        assert_eq!(file_name("..", "https://a.test/"), "a.test");
    }
}
