//! Tools that work on pages: highlights that come back, a search through
//! every open tab, articles kept for reading offline, filling in your
//! address, the list of tabs making sound (with a volume for each), and
//! screenshots to draw on. Everything they keep stays on this computer.

use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::page_notes::page_key;
use super::*;

const HIGHLIGHTS: &str = include_str!("../../page/highlights.js");
const FILL: &str = include_str!("../../page/fill.js");
const ARTICLE: &str = include_str!("../../page/article.js");

/// Highlights kept for one page, and pages with highlights, at most.
const MARKS_PER_PAGE: usize = 200;
const PAGES_WITH_MARKS: usize = 2000;

/// What a page script was run for; its answer comes back later.
#[derive(Debug, Clone)]
pub(super) enum ToolCall {
    Highlight {
        window: WindowId,
        url: String,
    },
    Find {
        window: WindowId,
        q: String,
        tab: TabId,
    },
    Article {
        window: WindowId,
        url: String,
    },
    Fill {
        window: WindowId,
    },
    Shot {
        window: WindowId,
        title: String,
    },
}

/// One highlight: its letters without spaces, a little of what stands
/// around it (to tell it from the same words elsewhere), and as read.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Mark {
    text: String,
    #[serde(default)]
    before: String,
    #[serde(default)]
    after: String,
    #[serde(default)]
    shown: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(super) struct Marked {
    #[serde(default)]
    at: u64,
    marks: Vec<Mark>,
}

/// Page → its highlights, per profile.
pub(super) type Marks = BTreeMap<String, Marked>;

/// An article as saved for offline reading.
#[derive(Debug, Serialize, Deserialize)]
struct Article {
    url: String,
    #[serde(default)]
    at: u64,
    #[serde(default)]
    title: String,
    #[serde(default)]
    byline: String,
    #[serde(default)]
    site: String,
    blocks: Vec<Block>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Block {
    t: String,
    x: String,
}

fn text_of(result: Option<&Value>) -> String {
    result
        .and_then(|v| v["result"]["value"].as_str())
        .unwrap_or_default()
        .to_owned()
}

fn article_file(dir: &std::path::Path, url: &str) -> PathBuf {
    let mut h = DefaultHasher::new();
    url.split('#').next().unwrap_or(url).hash(&mut h);
    dir.join(format!("{:016x}.json", h.finish()))
}

/// The page's volume: every sound element now and later (dsurf's slider
/// wins over the site's own while it is not at 100 %).
fn volume_js(percent: u8) -> String {
    format!(
        "(() => {{ window.__dsurfVol = {};
  const all = (root, f) => {{ root.querySelectorAll('audio,video').forEach(f); }};
  const put = (m) => {{ if (window.__dsurfVol < 1 && Math.abs(m.volume - window.__dsurfVol) > .01) m.volume = window.__dsurfVol; }};
  if (window.__dsurfVol >= 1) all(document, (m) => (m.volume = 1)); else all(document, put);
  if (window.__dsurfVolOn) return; window.__dsurfVolOn = 1;
  for (const e of ['play', 'volumechange']) document.addEventListener(e, (x) => {{ if (x.target instanceof HTMLMediaElement) put(x.target); }}, true);
}})()",
        f64::from(percent.min(100)) / 100.0
    )
}

impl Browser {
    fn tool_call(&mut self, engine: &mut WebEngine, tab: TabId, js: String, call: ToolCall) {
        if let Ok(id) = engine.devtools_call(
            tab,
            "Runtime.evaluate",
            json!({"expression": js, "returnByValue": true}),
        ) {
            self.tool_calls.insert(id, call);
        }
    }

    /// The web page in `tab` (its address), if it is one.
    fn web_page(engine: &WebEngine, tab: Option<TabId>) -> Option<(TabId, String)> {
        let t = tab?;
        let url = engine.tab_state(t).ok()?.current().url.clone();
        url.starts_with("http").then_some((t, url))
    }

    // ------------------------------------------------------ highlights

    fn marks_file(&self, key: &str) -> Option<PathBuf> {
        let dir = self.stores.dir(key);
        (!dir.as_os_str().is_empty()).then(|| dir.join("dsurf-highlights.json"))
    }

    fn marks(&mut self, key: &str) -> &mut Marks {
        if !self.marks.contains_key(key) {
            let list = self
                .marks_file(key)
                .and_then(|f| std::fs::read(f).ok())
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default();
            self.marks.insert(key.to_owned(), list);
        }
        self.marks.get_mut(key).expect("inserted above")
    }

    fn save_marks(&mut self, key: &str) {
        let list = self.marks(key);
        while list.len() > PAGES_WITH_MARKS {
            let Some(old) = list
                .iter()
                .min_by_key(|(_, m)| m.at)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            list.remove(&old);
        }
        let bytes = serde_json::to_vec(list).unwrap_or_default();
        if let Some(f) = self.marks_file(key) {
            crate::bgwrite::save(&f, &bytes);
        }
    }

    fn page_marks(&mut self, key: &str, url: &str) -> Vec<Mark> {
        page_key(url)
            .and_then(|(_, page)| self.marks(key).get(&page).map(|m| m.marks.clone()))
            .unwrap_or_default()
    }

    /// How many highlights the page has (for the sidebar).
    pub(super) fn marks_count(&self, key: &str, url: &str) -> usize {
        page_key(url)
            .and_then(|(_, page)| self.marks.get(key)?.get(&page).map(|m| m.marks.len()))
            .unwrap_or(0)
    }

    /// A page finished loading: its highlights and its volume come back.
    pub(super) fn tools_loaded(&mut self, engine: &mut WebEngine, tab: TabId) {
        let Some(window) = self.window_of(tab) else {
            return;
        };
        if let Some(v) = self.volumes.get(&tab) {
            let js = volume_js(*v);
            self.page_js(engine, tab, &js);
        }
        if self.private_windows.contains(&window) || Some(window) == self.mcp_window {
            return;
        }
        let Some((_, url)) = Self::web_page(engine, Some(tab)) else {
            return;
        };
        let key = self.win_profile(window);
        let marks = self.page_marks(&key, &url);
        if !marks.is_empty() {
            let js = hl_js("show", &marks);
            self.page_js(engine, tab, &js);
        }
    }

    fn on_highlight(&mut self, engine: &WebEngine, window: WindowId, url: &str, answer: &str) {
        let v: Value = serde_json::from_str(answer).unwrap_or(Value::Null);
        let Some((_, page)) = page_key(url) else {
            return;
        };
        let key = self.win_profile(window);
        let now = now_secs();
        let entry = self.marks(&key).entry(page.clone()).or_default();
        if let Ok(m) = serde_json::from_value::<Mark>(v["mark"].clone()) {
            if entry.marks.len() >= MARKS_PER_PAGE {
                self.toast(
                    engine,
                    window,
                    "This page has as many highlights as dsurf keeps",
                );
                return;
            }
            entry.marks.push(m);
            entry.at = now;
            self.toast(engine, window, "Highlighted; it will be here next time");
        } else if let Some(gone) = v["gone"].as_array() {
            let gone: Vec<usize> = gone
                .iter()
                .filter_map(|i| usize::try_from(i.as_u64()?).ok())
                .collect();
            let mut i = 0;
            entry.marks.retain(|_| {
                i += 1;
                !gone.contains(&(i - 1))
            });
            self.toast(engine, window, "Highlight removed");
        } else {
            self.toast(
                engine,
                window,
                if v["long"] == true {
                    "That is too much text for one highlight"
                } else {
                    "Select some text on the page first"
                },
            );
        }
        let list = self.marks(&key);
        if list.get(&page).is_some_and(|m| m.marks.is_empty()) {
            list.remove(&page);
        }
        self.save_marks(&key);
        self.dirty.insert(window);
    }

    /// "Forget this site": its highlights and saved articles go too.
    pub(super) fn forget_site_tools(&mut self, key: &str, site: &str) {
        let before = self.marks(key).len();
        self.marks(key).retain(|page, _| {
            let host = page.split(['/', '?', '#']).next().unwrap_or(page);
            !(host == site || host.ends_with(&format!(".{site}")))
        });
        if self.marks(key).len() != before {
            self.save_marks(key);
        }
    }

    // ------------------------------------------------ offline articles

    fn articles_dir(&self, key: &str) -> Option<PathBuf> {
        let dir = self.stores.dir(key);
        (!dir.as_os_str().is_empty()).then(|| dir.join("dsurf-reading"))
    }

    /// Keep the article of `tab` for reading offline ("Read later").
    pub(super) fn keep_article(&mut self, engine: &mut WebEngine, window: WindowId, tab: TabId) {
        if self.private_windows.contains(&window) {
            return;
        }
        if let Some((t, url)) = Self::web_page(engine, Some(tab)) {
            let js = format!(
                "(() => {{ {}\n return (\n{ARTICLE}\n); }})()",
                extras::READABILITY
            );
            self.tool_call(engine, t, js, ToolCall::Article { window, url });
        }
    }

    pub(super) fn has_article(&self, key: &str, url: &str) -> bool {
        self.articles_dir(key)
            .is_some_and(|d| article_file(&d, url).is_file())
    }

    /// Drop saved articles no longer on the reading list.
    fn tidy_articles(&mut self, key: &str) {
        let Some(dir) = self.articles_dir(key) else {
            return;
        };
        let store = self.stores.get(key);
        let id = store.bookmarks.folder(import::READING_LIST, now_secs());
        let keep: HashSet<PathBuf> = store
            .bookmarks
            .node(id)
            .map(|n| {
                n.children
                    .iter()
                    .filter_map(|c| Some(article_file(&dir, c.url.as_deref()?)))
                    .collect()
            })
            .unwrap_or_default();
        for f in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let p = f.path();
            if p.extension().is_some_and(|e| e == "json") && !keep.contains(&p) {
                let _ = std::fs::remove_file(p);
            }
        }
    }

    fn on_article(&mut self, engine: &WebEngine, window: WindowId, url: &str, answer: &str) {
        let key = self.win_profile(window);
        let Some(dir) = self.articles_dir(&key) else {
            return;
        };
        let mut v: Value = serde_json::from_str(answer).unwrap_or(Value::Null);
        v["url"] = json!(url);
        v["at"] = json!(now_secs());
        let Ok(a) = serde_json::from_value::<Article>(v) else {
            return; // no article on it: the link alone is on the list
        };
        if a.blocks.is_empty() {
            return;
        }
        self.tidy_articles(&key);
        let ok = std::fs::create_dir_all(&dir).is_ok()
            && std::fs::write(
                article_file(&dir, url),
                serde_json::to_vec(&a).unwrap_or_default(),
            )
            .is_ok();
        if ok {
            self.toast(
                engine,
                window,
                "Saved to your reading list, also for reading offline",
            );
        }
    }

    // ---------------------------------------------------- open tabs search

    /// Whether a page of `window` may name the tabs of `other`: a private
    /// window's tabs are listed only in that window itself.
    pub(super) fn may_list(&self, window: WindowId, other: WindowId) -> bool {
        other == window
            || (Some(other) != self.mcp_window && !self.private_windows.contains(&other))
    }

    fn find_tabs(&mut self, engine: &mut WebEngine, window: WindowId, q: &str) {
        let q = q.trim().to_owned();
        self.tool_calls
            .retain(|_, c| !matches!(c, ToolCall::Find { .. }));
        engine.dock_execute(
            window,
            &format!(
                "window.dsurf && dsurf.tabHits && dsurf.tabHits({}, null)",
                json!(q)
            ),
        );
        if q.chars().count() < 2 {
            return;
        }
        let key = self.win_profile(window);
        let tabs: Vec<TabId> = self
            .windows
            .iter()
            .filter(|(w, _)| self.may_list(window, **w) && self.win_profile(**w) == key)
            .flat_map(|(_, m)| m.all_tabs())
            .filter(|t| engine.ui_tab_page(*t).is_none())
            .collect();
        for t in tabs {
            let asleep = engine
                .tab_state(t)
                .is_ok_and(|s| s.lifecycle == Lifecycle::Discarded);
            if asleep {
                // Not loaded: what dsurf remembers of its text.
                let url = engine
                    .tab_state(t)
                    .map(|s| s.current().url.clone())
                    .unwrap_or_default();
                if let Some(s) = self.stores.get(&key).page_text.snippet(&url, &q) {
                    self.push_hit(engine, window, &q, t, 1, &[s]);
                }
                continue;
            }
            let js = format!(
                "(() => {{ const q = {}.toLowerCase(), raw = (document.body?.innerText || '').slice(0, 2e6), t = raw.toLowerCase();
  let n = 0; const s = [];
  if (t.length === raw.length) for (let i = t.indexOf(q); i >= 0 && n < 999; i = t.indexOf(q, i + q.length)) {{ n++; if (s.length < 3) s.push(raw.slice(Math.max(0, i - 50), i + q.length + 70).replace(/\\s+/g, ' ')); }}
  return JSON.stringify({{ n, s }}); }})()",
                json!(q)
            );
            self.tool_call(
                engine,
                t,
                js,
                ToolCall::Find {
                    window,
                    q: q.clone(),
                    tab: t,
                },
            );
        }
    }

    fn push_hit(
        &self,
        engine: &WebEngine,
        window: WindowId,
        q: &str,
        tab: TabId,
        n: u64,
        lines: &[String],
    ) {
        let mut j = self.tab_json(engine, tab);
        j["n"] = json!(n);
        j["lines"] = json!(lines);
        engine.dock_execute(
            window,
            &format!(
                "window.dsurf && dsurf.tabHits && dsurf.tabHits({}, {j})",
                json!(q)
            ),
        );
    }

    // ------------------------------------------------------------ answers

    pub(super) fn on_tool_result(
        &mut self,
        engine: &mut WebEngine,
        call: ToolCall,
        result: Option<Value>,
    ) {
        match call {
            ToolCall::Highlight { window, url } => {
                self.on_highlight(engine, window, &url, &text_of(result.as_ref()));
            }
            ToolCall::Find { window, q, tab } => {
                let v: Value =
                    serde_json::from_str(&text_of(result.as_ref())).unwrap_or(Value::Null);
                let n = v["n"].as_u64().unwrap_or(0);
                if n > 0 {
                    let lines: Vec<String> =
                        serde_json::from_value(v["s"].clone()).unwrap_or_default();
                    self.push_hit(engine, window, &q, tab, n, &lines);
                }
            }
            ToolCall::Article { window, url } => {
                self.on_article(engine, window, &url, &text_of(result.as_ref()));
                self.refresh_library(engine, window);
            }
            ToolCall::Fill { window } => {
                let n = result
                    .as_ref()
                    .and_then(|v| v["result"]["value"].as_u64())
                    .unwrap_or(0);
                let msg = match n {
                    0 => "No empty name or address field found on this page".to_owned(),
                    1 => "Filled 1 field".to_owned(),
                    n => format!("Filled {n} fields; check them before you send"),
                };
                self.toast(engine, window, &msg);
            }
            ToolCall::Shot { window, title } => {
                let Some(data) = result.as_ref().and_then(|v| v["data"].as_str()) else {
                    self.toast(engine, window, "Screenshot failed");
                    return;
                };
                self.shot = json!({"title": title, "data": data});
                self.open_page_tab(engine, window, "shot.html");
                self.push_shot(engine, window);
            }
        }
    }

    fn push_shot(&self, engine: &WebEngine, window: WindowId) {
        engine.dock_execute(
            window,
            &format!("window.dsurf && dsurf.shot && dsurf.shot({})", self.shot),
        );
    }

    // ------------------------------------------------------------- sound

    /// Every tab making sound (or turned down), in every window.
    fn push_sounds(&self, engine: &WebEngine, window: WindowId) {
        let mut list = Vec::new();
        for (w, m) in &self.windows {
            if !self.may_list(window, *w) {
                continue;
            }
            for t in m.all_tabs() {
                if !self.playing.contains(&t)
                    && !self.volumes.contains_key(&t)
                    && !engine.is_audio_muted(t)
                {
                    continue;
                }
                let mut j = self.tab_json(engine, t);
                j["window"] = json!(w.0);
                j["volume"] = json!(self.volumes.get(&t).copied().unwrap_or(100));
                list.push(j);
            }
        }
        engine.dock_execute(
            window,
            &format!(
                "window.dsurf && dsurf.sounds && dsurf.sounds({})",
                json!(list)
            ),
        );
    }

    /// `None` = not one of these commands.
    pub(super) fn run_page_tools(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        cmd: &str,
        v: &Value,
        tab: Option<TabId>,
    ) -> Option<bool> {
        Some(match cmd {
            "highlight" => {
                let Some((t, url)) = Self::web_page(engine, tab) else {
                    self.toast(engine, window, "Only web pages can be highlighted");
                    return Some(false);
                };
                if self.private_windows.contains(&window) {
                    self.toast(engine, window, "Private windows keep no highlights");
                    return Some(false);
                }
                let key = self.win_profile(window);
                let marks = self.page_marks(&key, &url);
                let js = hl_js("toggle", &marks);
                self.tool_call(engine, t, js, ToolCall::Highlight { window, url });
                false
            }
            "highlight_next" => {
                if let Some((t, _)) = Self::web_page(engine, tab) {
                    self.page_js(engine, t, &hl_js("next", &[]));
                }
                false
            }
            "highlights_clear" => {
                if let Some((t, url)) = Self::web_page(engine, tab)
                    && let Some((_, page)) = page_key(&url)
                {
                    let key = self.win_profile(window);
                    self.marks(&key).remove(&page);
                    self.save_marks(&key);
                    self.page_js(engine, t, &hl_js("show", &[]));
                    self.toast(engine, window, "Highlights of this page removed");
                }
                true
            }
            // A note with everything highlighted on the page.
            "highlights_note" => {
                if let Some((_, url)) = Self::web_page(engine, tab) {
                    let key = self.win_profile(window);
                    let text = self
                        .page_marks(&key, &url)
                        .iter()
                        .map(|m| m.shown.as_str())
                        .collect::<Vec<_>>()
                        .join("\n\n");
                    return self.run_notes(
                        engine,
                        window,
                        "page_note",
                        &json!({"selection": text}),
                        tab,
                    );
                }
                false
            }
            "find_tabs" => {
                self.find_tabs(engine, window, &vs(v, "text"));
                false
            }
            "find_tabs_page" => {
                // A Library just opening asks for its data when it is ready.
                let open = self.page_open(engine, window, "library.html");
                self.library_tab = "tabs".into();
                self.open_page_tab(engine, window, "library.html");
                if open {
                    self.push_library(engine, window, "");
                }
                false
            }
            "find_tabs_go" => {
                let Some(t) = v["tab"].as_u64().map(TabId) else {
                    return Some(false);
                };
                if let Some(w) = self.window_of(t) {
                    if let Some(m) = self.windows.get_mut(&w) {
                        m.activate(t);
                    }
                    if w != window {
                        engine.window_show(w);
                    }
                    self.apply(engine, w);
                    engine.focus_tab(t);
                    self.page_js(
                        engine,
                        t,
                        &format!(
                            "getSelection().removeAllRanges(); window.find({}, false, false, true)",
                            json!(vs(v, "text"))
                        ),
                    );
                    self.dirty.insert(w);
                }
                true
            }
            "article_open" => {
                let key = self.win_profile(window);
                let url = vs(v, "url");
                self.article = self
                    .articles_dir(&key)
                    .and_then(|d| std::fs::read(article_file(&d, &url)).ok())
                    .and_then(|b| serde_json::from_slice(&b).ok())
                    .unwrap_or(Value::Null);
                if self.article.is_null() {
                    self.toast(engine, window, "No offline copy of this page");
                    return Some(false);
                }
                engine.dock_hide(window);
                self.open_page_tab(engine, window, "article.html");
                self.push_article(engine, window);
                true
            }
            "article_ready" => {
                self.push_state(engine, window);
                self.push_article(engine, window);
                false
            }
            "fill_details" => {
                let me = crate::prefs::with(|p| p.details.clone());
                if me.values().all(|x| x.trim().is_empty()) {
                    self.toast(engine, window, "Fill in your details in Settings first");
                    return self.run_panel(
                        engine,
                        window,
                        "open_settings",
                        &json!({"pane": "details"}),
                        tab,
                    );
                }
                if let Some((t, _)) = Self::web_page(engine, tab) {
                    let js = format!(
                        "(() => {{ const DSURF_ME = {}; return (\n{FILL}\n); }})()",
                        json!(me)
                    );
                    self.tool_call(engine, t, js, ToolCall::Fill { window });
                }
                false
            }
            "sound_list" => {
                self.push_sounds(engine, window);
                false
            }
            "sound_volume" => {
                if let (Some(t), Some(n)) = (v["tab"].as_u64().map(TabId), v["volume"].as_u64()) {
                    let n = u8::try_from(n.min(100)).unwrap_or(100);
                    if n == 100 {
                        self.volumes.remove(&t);
                    } else {
                        self.volumes.insert(t, n);
                    }
                    self.page_js(engine, t, &volume_js(n));
                }
                false
            }
            "screenshot_edit" => {
                let Some((t, _)) = Self::web_page(engine, tab) else {
                    self.toast(engine, window, "Open a web page first");
                    return Some(false);
                };
                let title = engine
                    .tab_state(t)
                    .map(|s| s.current().title.clone())
                    .unwrap_or_default();
                match engine.devtools_call(
                    t,
                    "Page.captureScreenshot",
                    json!({"format": "png", "captureBeyondViewport": false}),
                ) {
                    Ok(id) => {
                        self.tool_calls.insert(id, ToolCall::Shot { window, title });
                    }
                    Err(e) => self.toast(engine, window, &format!("Screenshot failed: {e}")),
                }
                false
            }
            "shot_ready" => {
                self.push_state(engine, window);
                self.push_shot(engine, window);
                false
            }
            "shot_save" => {
                let title = vs(v, "title");
                self.save_screenshot(engine, window, &title, "png", Some(v.clone()));
                false
            }
            "shot_copied" => {
                self.toast(engine, window, "Picture copied");
                false
            }
            _ => return None,
        })
    }

    fn push_article(&self, engine: &WebEngine, window: WindowId) {
        engine.dock_execute(
            window,
            &format!(
                "window.dsurf && dsurf.article && dsurf.article({})",
                self.article
            ),
        );
    }
}

fn hl_js(op: &str, marks: &[Mark]) -> String {
    format!(
        "(() => {{ const DSURF_HL = {}; return (\n{HIGHLIGHTS}\n); }})()",
        json!({"op": op, "marks": marks})
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_scripts_have_no_line_that_ends_the_wrapper() {
        // The scripts are wrapped as an expression: no trailing semicolon.
        for s in [HIGHLIGHTS, FILL, ARTICLE] {
            assert!(s.trim_end().ends_with("})()"));
        }
        assert!(volume_js(40).contains("__dsurfVol = 0.4"));
        assert!(volume_js(255).contains("__dsurfVol = 1;"));
    }

    #[test]
    fn articles_have_one_file_per_page() {
        let d = std::path::Path::new("x");
        assert_eq!(
            article_file(d, "https://a.test/p#part"),
            article_file(d, "https://a.test/p")
        );
        assert_ne!(
            article_file(d, "https://a.test/p"),
            article_file(d, "https://a.test/q")
        );
    }
}
