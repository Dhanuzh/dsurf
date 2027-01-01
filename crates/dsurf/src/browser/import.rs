//! Bookmarks, Share and "Import from another browser".
//!
//! Reading another browser's databases can take a moment (SQLite copies of
//! History / places.sqlite), so scans and imports run on a worker thread
//! and hand their result back to the UI thread as a command.

use std::sync::Mutex;

use dsurf_engine::{Engine, Lifecycle, TabId, WindowId};
use dsurf_engine_tauri::{TOPBAR_FULL, WebEngine};
use dsurf_import as imp;
use dsurf_tabs::bookmarks::Item;
use serde_json::{Value, json};

use super::{Browser, now_secs};
use crate::log;

/// What the page leaves free for the bookmarks bar: a thin strip that is
/// pulled down over the page, or the title bar of a little window.
const TOPBAR_CLOSED: i32 = 8;
const TOPBAR_LITTLE: i32 = 38;

/// A finished import waiting for the UI thread.
#[derive(Debug, Default)]
struct Outcome {
    /// dsurf profile the data goes into (`""` = default).
    target: String,
    browser: String,
    bookmarks: Vec<Item>,
    partial: bool,
    visits: Vec<(String, String, u64)>,
    essentials: Vec<(String, String)>,
    spaces: Vec<imp::ImportedSpace>,
    errors: Vec<String>,
}

/// Spaces and pinned tabs per space brought over at most.
const MAX_SPACES: usize = 12;
const MAX_SPACE_TABS: usize = 40;

/// `(title, url)` of each.
type Links = Vec<(String, String)>;

/// Links of a pinned tree in order, folders opened.
fn links(nodes: &[imp::ImportNode], out: &mut Links) {
    for n in nodes {
        match n {
            imp::ImportNode::Link { title, url } => out.push((title.clone(), url.clone())),
            imp::ImportNode::Folder { children, .. } => links(children, out),
        }
    }
}

static OUTCOME: Mutex<Option<Outcome>> = Mutex::new(None);
static BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn item(n: imp::ImportNode) -> Item {
    match n {
        imp::ImportNode::Folder { title, children } => Item::Folder {
            title,
            children: children.into_iter().map(item).collect(),
        },
        imp::ImportNode::Link { title, url } => Item::Link { title, url },
    }
}

fn err_text(e: &imp::ImportError) -> &'static str {
    match e {
        imp::ImportError::Missing => "not found",
        imp::ImportError::Permission => "access denied",
        imp::ImportError::Busy => "in use; close that browser and try again",
        imp::ImportError::Unreadable => "unreadable",
    }
}

/// Where the browsers live: the real home, or `DSURF_IMPORT_HOME` (a
/// scratch home laid out like this OS's, used by the selftest).
fn locations() -> Option<imp::Locations> {
    let mut loc = imp::Locations::from_env()?;
    if let Some(h) = std::env::var_os("DSURF_IMPORT_HOME") {
        let h = std::path::PathBuf::from(h);
        loc.local_app_data = Some(h.join("Local"));
        loc.app_data = Some(h.join("Roaming"));
        loc.home = h;
    }
    Some(loc)
}

/// Browsers on this device with something to import (blocking).
pub(crate) fn scan() -> Value {
    let Some(loc) = locations() else {
        return json!([]);
    };
    imp::discover(&loc)
        .into_iter()
        .map(|s| {
            json!({
                "id": s.browser.id(),
                "name": s.browser.name(),
                "needs_permission": s.needs_permission,
                "profiles": s.profiles.iter().map(|p| json!({
                    "id": p.id, "name": p.name, "bookmarks": p.bookmarks,
                    "history": p.history, "essentials": p.essentials,
                    "spaces": s.browser == imp::Browser::Arc && p.essentials,
                })).collect::<Vec<_>>(),
            })
        })
        .collect()
}

/// Read the chosen data (blocking).
fn read(
    browser: imp::Browser,
    profile: &str,
    what: (bool, bool, bool, bool),
    target: String,
) -> Outcome {
    let mut out = Outcome {
        target,
        browser: browser.name().to_owned(),
        ..Outcome::default()
    };
    let Some(loc) = locations() else {
        out.errors.push("no home directory".into());
        return out;
    };
    if what.0 {
        match imp::bookmarks(&loc, browser, profile) {
            Ok((nodes, partial)) => {
                out.bookmarks = nodes.into_iter().map(item).collect();
                out.partial = partial;
            }
            Err(e) => out.errors.push(format!("Bookmarks: {}", err_text(&e))),
        }
    }
    if what.1 {
        let now = i64::try_from(now_secs()).unwrap_or(i64::MAX);
        match imp::history(&loc, browser, profile, now) {
            Ok(v) => {
                out.visits = v
                    .into_iter()
                    .filter(|x| imp::is_allowed_str(&x.url))
                    .map(|x| (x.url, x.title, u64::try_from(x.visited_at).unwrap_or(0)))
                    .collect();
            }
            Err(e) => out.errors.push(format!("History: {}", err_text(&e))),
        }
    }
    if what.2 {
        match imp::essentials(&loc, browser, profile) {
            Ok(v) => out.essentials = v.into_iter().map(|e| (e.title, e.url)).collect(),
            Err(e) => out.errors.push(format!("Essentials: {}", err_text(&e))),
        }
    }
    if what.3 {
        match imp::spaces(&loc, browser, profile) {
            Ok(v) => out.spaces = v,
            Err(e) => out.errors.push(format!("Spaces: {}", err_text(&e))),
        }
    }
    out
}

/// QR code of `text` as an SVG document (share sheet).
pub(crate) fn qr_svg(text: &str) -> Option<String> {
    let code =
        qrcode::QrCode::with_error_correction_level(text.as_bytes(), qrcode::EcLevel::M).ok()?;
    Some(
        code.render::<qrcode::render::svg::Color>()
            .min_dimensions(180, 180)
            .quiet_zone(true)
            .dark_color(qrcode::render::svg::Color("#111"))
            .light_color(qrcode::render::svg::Color("#fff"))
            .build(),
    )
}

/// Web share targets: (id, name, URL template with `{u}` and `{t}`).
pub(crate) const SHARE_TARGETS: &[(&str, &str, &str)] = &[
    ("email", "Email", "mailto:?subject={t}&body={u}"),
    ("x", "X", "https://x.com/intent/post?url={u}&text={t}"),
    (
        "bluesky",
        "Bluesky",
        "https://bsky.app/intent/compose?text={t}%20{u}",
    ),
    (
        "reddit",
        "Reddit",
        "https://www.reddit.com/submit?url={u}&title={t}",
    ),
    (
        "linkedin",
        "LinkedIn",
        "https://www.linkedin.com/sharing/share-offsite/?url={u}",
    ),
    ("whatsapp", "WhatsApp", "https://wa.me/?text={t}%20{u}"),
    (
        "telegram",
        "Telegram",
        "https://t.me/share/url?url={u}&text={t}",
    ),
];

fn enc(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes())
        .collect::<String>()
        .replace('+', "%20")
}

/// The bookmarks folder that holds the reading list.
pub(super) const READING_LIST: &str = "Reading list";

impl Browser {
    /// Bookmark, share and import commands; `None` = not one of them.
    pub(super) fn run_import(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        cmd: &str,
        v: &Value,
        tab: Option<TabId>,
    ) -> Option<bool> {
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
        Some(match cmd {
            // ------------------------------------------------ bookmarks
            "bookmark_toggle" => {
                let Some(st) = tab.and_then(|t| engine.tab_state(t).ok()) else {
                    return Some(false);
                };
                let cur = st.current().clone();
                if !imp::is_allowed_str(&cur.url) {
                    self.toast(engine, window, "Only web pages can be bookmarked");
                    return Some(false);
                }
                let key = self.win_profile(window);
                let store = self.stores.get(&key);
                let msg = if let Some(id) = store.bookmarks.find_url(&cur.url) {
                    store.bookmarks.remove(id);
                    "Bookmark removed"
                } else {
                    let title = if cur.title.is_empty() {
                        &cur.url
                    } else {
                        &cur.title
                    };
                    store.bookmarks.add(title, &cur.url, now_secs());
                    "Bookmarked"
                };
                store.bookmarks_dirty += 1;
                store.save();
                self.toast(engine, window, msg);
                self.dirty.insert(window);
                self.refresh_library(engine, window);
                false
            }
            "bookmark_remove" | "bookmark_rename" => {
                let id = v.get("id").and_then(Value::as_u64).unwrap_or(0);
                let key = self.win_profile(window);
                let store = self.stores.get(&key);
                let mut gone = None;
                let ok = if cmd == "bookmark_remove" {
                    gone = store.bookmarks.take(id);
                    gone.is_some()
                } else {
                    let t = s("title");
                    !t.trim().is_empty() && store.bookmarks.rename(id, t.trim())
                };
                if ok {
                    store.bookmarks_dirty += 1;
                    store.save();
                }
                if let Some((node, folder, index)) = gone {
                    let title: String = node.title.chars().take(60).collect();
                    let text = if node.is_folder() {
                        format!("Removed the folder “{title}” and its bookmarks")
                    } else {
                        format!("Removed “{title}”")
                    };
                    let undo = super::undo::Undo::Bookmark {
                        profile: key,
                        node,
                        folder,
                        index,
                    };
                    self.toast_undo(engine, window, &text, undo);
                }
                self.dirty.insert(window);
                self.refresh_library(engine, window);
                false
            }
            "toggle_bookmarks_bar" => {
                let on = !crate::prefs::with(|p| p.bookmarks_bar);
                let _ = crate::prefs::update(|p| p.patch(&json!({"bookmarks_bar": on})));
                self.topbar_sig.clear();
                let ids: Vec<WindowId> = self.windows.keys().copied().collect();
                self.dirty.extend(ids);
                self.toast(
                    engine,
                    window,
                    if on {
                        "Bookmarks bar on: hover the top edge of the page"
                    } else {
                        "Bookmarks bar off"
                    },
                );
                false
            }
            "topbar_hover" => {
                let open = v.get("on").and_then(Value::as_bool).unwrap_or(false);
                // A little window's strip is its title bar: always open.
                if self.little.contains(&window) {
                    return Some(false);
                }
                // Over the bar's drag area the page no longer sees the
                // pointer, though it is still there: the check closes it.
                if open {
                    self.topbar_pull(engine, window);
                } else if !engine.window_moving()
                    && engine.cursor_in_top(window, TOPBAR_FULL) != Some(true)
                {
                    self.topbar_drop(engine, window);
                }
                false
            }
            "bookmarks_bar_rendered" => {
                let n = v.get("n").and_then(Value::as_u64).unwrap_or(0);
                self.topbar_rendered
                    .insert(window, usize::try_from(n).unwrap_or(0));
                false
            }
            "bookmarks_bar_ready" => {
                self.topbar_sig.remove(&window);
                self.sync_topbar(engine, window);
                // The bar shows the page's title in a little window.
                self.dirty.insert(window);
                false
            }
            // A folder on the bookmarks bar (or the overflow, id 0): list it
            // in the command bar.
            // Reading list: pages saved for later, a bookmarks folder.
            "read_later" => {
                let t = v.get("tab").and_then(Value::as_u64).map(TabId).or(tab);
                let Some(st) = t.and_then(|t| engine.tab_state(t).ok()) else {
                    return Some(false);
                };
                let cur = st.current().clone();
                if !imp::is_allowed_str(&cur.url) {
                    self.toast(engine, window, "Only web pages can go on the reading list");
                    return Some(false);
                }
                let key = self.win_profile(window);
                let store = self.stores.get(&key);
                let title = if cur.title.is_empty() {
                    cur.url.clone()
                } else {
                    cur.title.clone()
                };
                let added = store
                    .bookmarks
                    .add_to(READING_LIST, &title, &cur.url, now_secs())
                    .is_some();
                store.bookmarks_dirty += 1;
                store.save();
                self.toast_action(
                    engine,
                    window,
                    if added {
                        "Saved to your reading list"
                    } else {
                        "Already on your reading list"
                    },
                    "Open the list",
                    "reading_list",
                );
                self.refresh_library(engine, window);
                if let Some(t) = t {
                    self.keep_article(engine, window, t);
                }
                false
            }
            "reading_list" => {
                let key = self.win_profile(window);
                let store = self.stores.get(&key);
                let id = store.bookmarks.folder(READING_LIST, now_secs());
                store.bookmarks_dirty += 1;
                let empty = store
                    .bookmarks
                    .node(id)
                    .is_none_or(|n| n.children.is_empty());
                if empty {
                    self.toast(engine, window, "Your reading list is empty: “Read later” (Ctrl+K or a tab's menu) saves pages here");
                    return Some(false);
                }
                return self.run_import(
                    engine,
                    window,
                    "bookmark_folder",
                    &json!({"cmd": "bookmark_folder", "id": id}),
                    tab,
                );
            }
            "bookmark_folder" => {
                let id = v.get("id").and_then(Value::as_u64).unwrap_or(0);
                let key = self.win_profile(window);
                let store = self.stores.get(&key);
                let (title, nodes) = if id == 0 {
                    ("Bookmarks".to_owned(), store.bookmarks.roots.clone())
                } else {
                    match store.bookmarks.node(id) {
                        Some(n) => (n.title.clone(), n.children.clone()),
                        None => return Some(false),
                    }
                };
                let items: Vec<Value> = nodes
                    .iter()
                    .take(400)
                    .map(|n| {
                        let offline = n.url.as_deref().is_some_and(|u| self.has_article(&key, u));
                        json!({"id": n.id, "title": n.title, "url": n.url, "folder": n.url.is_none(), "offline": offline})
                    })
                    .collect();
                let data = json!({"title": title, "items": items});
                self.open_float(engine, window, "bookmarks");
                engine.float_execute(
                    window,
                    &format!(
                        "window.dsurf && dsurf.bookmarkFolder && dsurf.bookmarkFolder({data})"
                    ),
                );
                false
            }
            // ------------------------------------------------ screenshot
            "screenshot" => {
                let Some(t) = tab else { return Some(false) };
                let title = engine
                    .tab_state(t)
                    .map(|s| s.current().title.clone())
                    .unwrap_or_default();
                match engine.devtools_call(
                    t,
                    "Page.captureScreenshot",
                    json!({"format": "png", "captureBeyondViewport": false}),
                ) {
                    Ok(call) => {
                        self.screenshot_calls.insert(call, (window, title, "png"));
                    }
                    Err(e) => self.toast(engine, window, &format!("Screenshot failed: {e}")),
                }
                false
            }
            // The whole page, top to bottom (first its size, then the shot).
            "screenshot_full" => {
                let Some(t) = tab else { return Some(false) };
                let title = engine
                    .tab_state(t)
                    .map(|s| s.current().title.clone())
                    .unwrap_or_default();
                match engine.devtools_call(
                    t,
                    "Runtime.evaluate",
                    json!({"expression": "({w: Math.max(document.documentElement.scrollWidth, innerWidth), h: Math.max(document.documentElement.scrollHeight, document.body ? document.body.scrollHeight : 0, innerHeight)})", "returnByValue": true}),
                ) {
                    Ok(call) => {
                        self.full_shot_calls.insert(call, (window, t, title));
                    }
                    Err(e) => self.toast(engine, window, &format!("Screenshot failed: {e}")),
                }
                false
            }
            // Save the page as a PDF (as printed, with backgrounds).
            "save_pdf" => {
                let Some(t) = tab else { return Some(false) };
                let title = engine
                    .tab_state(t)
                    .map(|s| s.current().title.clone())
                    .unwrap_or_default();
                match engine.devtools_call(t, "Page.printToPDF", json!({"printBackground": true})) {
                    Ok(call) => {
                        self.screenshot_calls.insert(call, (window, title, "pdf"));
                    }
                    Err(e) => self.toast(engine, window, &format!("PDF failed: {e}")),
                }
                false
            }
            // ------------------------------------------------ share sheet
            "share" | "share_sheet" => {
                let Some(st) = tab.and_then(|t| engine.tab_state(t).ok()) else {
                    return Some(false);
                };
                let cur = st.current().clone();
                let data = json!({
                    "url": cur.url,
                    "title": cur.title,
                    "qr": qr_svg(&cur.url),
                    "targets": SHARE_TARGETS.iter().map(|(id, name, _)| json!({"id": id, "name": name})).collect::<Vec<_>>(),
                    "system": cfg!(windows),
                });
                self.open_float(engine, window, "share");
                engine.float_execute(
                    window,
                    &format!("window.dsurf && dsurf.shareSheet && dsurf.shareSheet({data})"),
                );
                false
            }
            "share_to" => {
                let Some(st) = tab.and_then(|t| engine.tab_state(t).ok()) else {
                    return Some(false);
                };
                let cur = st.current().clone();
                let id = s("target");
                if let Some((_, _, tpl)) = SHARE_TARGETS.iter().find(|(i, _, _)| *i == id) {
                    let title = if cur.title.is_empty() {
                        cur.url.clone()
                    } else {
                        cur.title.clone()
                    };
                    let target = tpl
                        .replace("{u}", &enc(&cur.url))
                        .replace("{t}", &enc(&title));
                    if id == "email" {
                        super::open_external(&target);
                    } else {
                        self.open_tab(engine, window, &target, false);
                    }
                }
                false
            }
            // ------------------------------------------------ import
            "import_browser" => {
                self.panel_pane = "import".into();
                if self.page_open(engine, window, "settings.html") {
                    self.push_settings(engine, window);
                }
                self.open_page_tab(engine, window, "settings.html");
                self.dirty.insert(window);
                false
            }
            "import_scan" => {
                std::thread::spawn(move || {
                    let found = scan();
                    super::on_command(
                        window,
                        json!({"cmd": "import_sources", "sources": found}).to_string(),
                    );
                });
                false
            }
            "import_sources" => {
                let data = v.get("sources").cloned().unwrap_or(json!([]));
                let js =
                    format!("window.dsurf && dsurf.importSources && dsurf.importSources({data})");
                engine.dock_execute(window, &js);
                false
            }
            "import_run" => {
                let Some(browser) = imp::Browser::from_id(&s("browser")) else {
                    return Some(false);
                };
                if BUSY.swap(true, std::sync::atomic::Ordering::SeqCst) {
                    self.toast(engine, window, "An import is already running");
                    return Some(false);
                }
                let profile = s("profile");
                let flag = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
                let what = (
                    flag("bookmarks"),
                    flag("history"),
                    flag("essentials"),
                    flag("spaces"),
                );
                let target = self.win_profile(window);
                std::thread::spawn(move || {
                    let out = read(browser, &profile, what, target);
                    if let Ok(mut o) = OUTCOME.lock() {
                        *o = Some(out);
                    }
                    super::on_command(window, json!({"cmd": "import_done"}).to_string());
                });
                false
            }
            "import_done" => {
                BUSY.store(false, std::sync::atomic::Ordering::SeqCst);
                let Some(out) = OUTCOME.lock().ok().and_then(|mut o| o.take()) else {
                    return Some(false);
                };
                let result = self.apply_import(engine, window, out);
                log(&format!("dsurf: import {result}"));
                let js = format!("window.dsurf && dsurf.importDone && dsurf.importDone({result})");
                engine.dock_execute(window, &js);
                self.refresh_library(engine, window);
                self.dirty.insert(window);
                true
            }
            _ => return None,
        })
    }

    /// Store an import's data; returns counts for the UI.
    fn apply_import(&mut self, engine: &mut WebEngine, window: WindowId, out: Outcome) -> Value {
        let now = now_secs();
        let store = self.stores.get(&out.target);
        let bookmarks = if out.bookmarks.is_empty() {
            0
        } else {
            let n = store.bookmarks.import(
                &format!("Imported from {}", out.browser),
                out.bookmarks,
                now,
            );
            store.bookmarks_dirty += 1;
            n
        };
        let history = if out.visits.is_empty() {
            0
        } else {
            let n = store.history.import(out.visits);
            store.history_dirty += 1;
            n
        };
        store.save();
        let mut essentials = 0;
        for (_, url) in out.essentials.iter().take(12) {
            let have = self.windows.get(&window).is_some_and(|m| {
                m.essentials
                    .iter()
                    .any(|t| engine.tab_state(*t).is_ok_and(|s| s.current().url == *url))
            });
            if have || !imp::is_allowed_str(url) {
                continue;
            }
            if let Some(t) = self.open_tab(engine, window, url, true)
                && let Some(m) = self.windows.get_mut(&window)
            {
                if !m.essentials.contains(&t) {
                    m.toggle_essential(t);
                }
                essentials += 1;
            }
        }
        let (spaces, space_tabs) = self.import_spaces(engine, window, &out.spaces);
        if essentials > 0 || spaces > 0 {
            self.apply(engine, window);
        }
        let msg = format!(
            "Imported from {}: {bookmarks} bookmarks, {history} history pages{}",
            out.browser,
            if essentials > 0 {
                format!(", {essentials} essentials")
            } else {
                String::new()
            }
        );
        let msg = if spaces > 0 {
            format!("{msg}, {spaces} spaces with {space_tabs} pinned tabs")
        } else {
            msg
        };
        self.toast(engine, window, &msg);
        json!({
            "browser": out.browser,
            "bookmarks": bookmarks,
            "history": history,
            "essentials": essentials,
            "spaces": spaces,
            "partial": out.partial,
            "errors": out.errors,
        })
    }

    /// Another browser's spaces become spaces here, their pinned tabs pinned
    /// (asleep until opened). A space with the same name is filled, not
    /// duplicated; pages already pinned there are skipped.
    pub(super) fn import_spaces(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        spaces: &[imp::ImportedSpace],
    ) -> (usize, usize) {
        let Some(home) = self.windows.get(&window).map(|m| m.workspace().id) else {
            return (0, 0);
        };
        let (mut n_spaces, mut n_tabs) = (0, 0);
        for space in spaces.iter().take(MAX_SPACES) {
            // Loose tabs first, then a folder here for each one there
            // (folders inside it give it their links).
            let mut groups: Vec<(Option<&str>, Links)> = vec![(None, Vec::new())];
            for node in &space.pinned {
                match node {
                    imp::ImportNode::Link { title, url } => {
                        groups[0].1.push((title.clone(), url.clone()));
                    }
                    imp::ImportNode::Folder { title, children } => {
                        let mut list = Vec::new();
                        links(children, &mut list);
                        groups.push((Some(title), list));
                    }
                }
            }
            let Some(m) = self.windows.get_mut(&window) else {
                break;
            };
            let existing = m
                .workspaces
                .iter()
                .find(|w| w.name.eq_ignore_ascii_case(&space.name))
                .map(|w| w.id);
            let id = match existing {
                Some(id) => id,
                None => {
                    let icon = space.emoji.clone().unwrap_or_else(|| {
                        space
                            .name
                            .chars()
                            .next()
                            .map(|c| c.to_uppercase().to_string())
                            .unwrap_or_default()
                    });
                    let id = m.add_workspace(&space.name, &icon);
                    n_spaces += 1;
                    id
                }
            };
            m.switch_workspace(id);
            let ws = m.workspace();
            let have: Vec<String> = (ws.pinned.iter())
                .chain(ws.folders.iter().flat_map(|f| &f.tabs))
                .filter_map(|t| engine.tab_state(*t).ok().map(|s| s.current().url.clone()))
                .collect();
            let mut left = MAX_SPACE_TABS;
            for (folder, list) in groups {
                let mut inside = Vec::new();
                for (title, url) in list {
                    if left == 0 || !imp::is_allowed_str(&url) || have.contains(&url) {
                        continue;
                    }
                    left -= 1;
                    let Some(t) = self.open_tab(engine, window, &url, true) else {
                        continue;
                    };
                    if let Some(m) = self.windows.get_mut(&window) {
                        if m.workspace().id != id {
                            // Space routing sent it elsewhere: bring it back.
                            m.move_to_workspace(t, id);
                        }
                        m.toggle_pin(t);
                        m.set_pinned_url(t, &url);
                        if !title.trim().is_empty() {
                            m.rename(t, &title);
                        }
                    }
                    let _ = engine.set_lifecycle(t, Lifecycle::Discarded);
                    inside.push(t);
                    n_tabs += 1;
                }
                if let Some(name) = folder
                    && let Some(m) = self.windows.get_mut(&window)
                {
                    let name = name.trim();
                    let known = (m.workspace().folders.iter()).find(|f| f.name == name);
                    let known = known.map(|f| f.id);
                    m.gather(
                        &inside,
                        known,
                        if name.is_empty() { "Folder" } else { name },
                    );
                }
            }
        }
        if let Some(m) = self.windows.get_mut(&window) {
            m.switch_workspace(home);
        }
        if n_spaces > 0 {
            self.sync_spaces(window);
        }
        (n_spaces, n_tabs)
    }

    /// Pull the strip down: bookmarks and window buttons, over the page.
    pub(super) fn topbar_pull(&mut self, engine: &mut WebEngine, window: WindowId) {
        if self.little.contains(&window)
            || !engine.topbar_visible(window)
            || !self.topbar_open.insert(window)
        {
            return;
        }
        engine.topbar_execute(window, "window.dsurf && dsurf.pulled && dsurf.pulled(true)");
        engine.topbar_slide(window, true);
        schedule_topbar_check(window);
    }

    fn topbar_drop(&mut self, engine: &mut WebEngine, window: WindowId) {
        if self.topbar_open.remove(&window) {
            engine.topbar_execute(
                window,
                "window.dsurf && dsurf.pulled && dsurf.pulled(false)",
            );
            engine.topbar_slide(window, false);
        }
    }

    /// While the strip is open: close it when the pointer is elsewhere,
    /// else look again shortly.
    pub(super) fn topbar_check(&mut self, engine: &mut WebEngine, window: WindowId) {
        if !self.topbar_open.contains(&window) || self.little.contains(&window) {
            return;
        }
        // A menu or the command bar opened from the strip keeps it open.
        // So does dragging the window.
        let busy = engine.float_visible(window) || engine.window_moving();
        let inside = engine.cursor_in_top(window, TOPBAR_FULL + 6.0);
        if inside == Some(false) && !busy {
            self.topbar_drop(engine, window);
        } else if inside.is_some() {
            schedule_topbar_check(window);
        }
    }

    /// Show, update or hide the bookmarks bar of `window`.
    pub(super) fn sync_topbar(&mut self, engine: &mut WebEngine, window: WindowId) {
        if !self.windows.contains_key(&window) {
            return;
        }
        // A little window always has the strip: it is its title bar (page
        // title, copy link, open in the main window, window buttons).
        let little = self.little.contains(&window);
        let on = little || crate::prefs::with(|p| p.bookmarks_bar);
        let key = self.win_profile(window);
        let bar: Vec<Value> = if on && !little {
            self.stores
                .get(&key)
                .bookmarks
                .roots
                .iter()
                .take(60)
                .map(|n| json!({"id": n.id, "title": n.title, "url": n.url, "folder": n.url.is_none()}))
                .collect()
        } else {
            Vec::new()
        };
        // The bar is a thin strip until hovered (bookmarks + window buttons).
        let sig = if little {
            "\"little\"".to_owned()
        } else if on {
            Value::Array(bar).to_string()
        } else {
            String::new()
        };
        if self.topbar_sig.get(&window) == Some(&sig) {
            return;
        }
        self.topbar_sig.insert(window, sig.clone());
        if sig.is_empty() {
            engine.topbar_hide(window);
        } else {
            let h = if little { TOPBAR_LITTLE } else { TOPBAR_CLOSED };
            let open = self.topbar_open.contains(&window);
            engine.topbar_show(window, "bookmarks.html", h);
            engine.topbar_execute(
                window,
                &format!("window.dsurf && dsurf.bar && (dsurf.bar({sig}), dsurf.pulled({open}))"),
            );
        }
    }

    /// Write a captured page screenshot to the downloads folder.
    pub(super) fn save_screenshot(
        &mut self,
        engine: &WebEngine,
        window: WindowId,
        title: &str,
        ext: &str,
        result: Option<Value>,
    ) {
        let Some(bytes) = result
            .as_ref()
            .and_then(|v| v["data"].as_str())
            .and_then(b64)
        else {
            self.toast(
                engine,
                window,
                if ext == "pdf" {
                    "PDF failed"
                } else {
                    "Screenshot failed"
                },
            );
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
            .take(8)
            .collect::<Vec<_>>()
            .join(" ");
        let what = if ext == "pdf" { "Page" } else { "Screenshot" };
        let name = format!(
            "{what} {} {}.{ext}",
            if safe.is_empty() { "page" } else { &safe },
            now_secs()
        );
        let dir = crate::prefs::with(|p| p.download_dir.clone());
        let dir = if dir.is_empty() {
            crate::downloads_dir()
        } else {
            std::path::PathBuf::from(dir)
        };
        // Never overwrite an earlier one (two saves in the same second).
        let mut path = dir.join(&name);
        let mut n = 2;
        while path.exists() {
            path = dir.join(name.replacen(&format!(".{ext}"), &format!(" ({n}).{ext}"), 1));
            n += 1;
        }
        match std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, bytes)) {
            Ok(()) => self.toast(engine, window, &format!("Saved to {}", path.display())),
            Err(e) => self.toast(engine, window, &format!("Not saved: {e}")),
        }
    }

    /// Re-send Library data if the Library is open.
    pub(super) fn refresh_library(&mut self, engine: &WebEngine, window: WindowId) {
        if self.page_open(engine, window, "library.html") {
            self.push_library(engine, window, "");
        }
    }
}

/// Standard base64 (DevTools screenshot data).
fn b64(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let bytes: Vec<u8> = s
        .bytes()
        .filter(|c| !c.is_ascii_whitespace() && *c != b'=')
        .collect();
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        let mut n = 0u32;
        for (i, c) in chunk.iter().enumerate() {
            n |= val(*c)? << (18 - 6 * i);
        }
        let take = match chunk.len() {
            4 => 3,
            3 => 2,
            2 => 1,
            _ => return None,
        };
        for i in 0..take {
            out.push((n >> (16 - 8 * i)) as u8);
        }
    }
    Some(out)
}

/// Look at the bookmarks strip's pointer again in a moment.
fn schedule_topbar_check(window: WindowId) {
    dsurf_engine_tauri::post_ui_delayed(400, move || {
        crate::browser::on_op(crate::agent_host::Op::TopbarCheck { window });
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn base64_decodes() {
        assert_eq!(super::b64("aGVsbG8=").as_deref(), Some(&b"hello"[..]));
        assert_eq!(super::b64("aGk=").as_deref(), Some(&b"hi"[..]));
        assert!(super::b64("a$==").is_none());
    }
}
