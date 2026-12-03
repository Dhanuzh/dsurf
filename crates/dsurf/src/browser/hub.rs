//! Notes, Tasks, Time & Focus, and the Start page.
//!
//! - **Notes** are plain Markdown files in a folder the user owns
//!   (`Documents/dsurf Notes`, one subfolder per extra profile), so other
//!   apps can edit them too.
//! - **Tasks** are kept per profile. The page parses natural dates
//!   ("call Anna tomorrow 3pm") in the user's time zone and sends the due
//!   time; dsurf reminds once when it is due.
//! - **Time** counts, per site and day, how long a page was in front
//!   (on this device only, 30 days kept). A **focus** round blocks chosen
//!   sites until it ends.
//! - The **Start page** (Settings) replaces the address-bar-only new tab
//!   with a page of the day: clock, search, top sites, today's tasks, Work.

use std::collections::BTreeMap;
use std::path::PathBuf;

use dsurf_engine::{Engine, TabId, WindowId};
use dsurf_engine_cef::CefEngine;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Browser, now_secs};
use crate::prefs;

const HUB_WIDTH: i32 = 380;
/// Where a blocked site goes during a focus round.
const FOCUS_PAGE: &str = "about:blank#dsurf-focus=";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Task {
    pub id: u64,
    pub text: String,
    /// Unix seconds; 0 = no date.
    #[serde(default)]
    pub due: u64,
    #[serde(default)]
    pub done: bool,
    /// Page the task was written on (or `work:<id>`).
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub created: u64,
    #[serde(default)]
    pub reminded: bool,
}

/// Seconds in front per day ("YYYY-MM-DD" in UTC) and host.
#[derive(Debug, Default, Serialize, Deserialize)]
pub(crate) struct TimeLog {
    #[serde(default)]
    pub days: BTreeMap<String, BTreeMap<String, u64>>,
}

/// What is in front right now: (profile, host, since).
#[derive(Debug, Default)]
pub(crate) struct TimeNow {
    pub current: Option<(String, String, u64)>,
}

/// A running focus round.
#[derive(Debug, Clone, Default)]
pub(crate) struct Focus {
    pub until: u64,
    pub sites: Vec<String>,
}

fn day_key(secs: u64) -> String {
    // Days since the epoch → civil date (UTC), Howard Hinnant's algorithm.
    let days = i64::try_from(secs / 86_400).unwrap_or(0);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{:02}-{:02}", if m <= 2 { y + 1 } else { y }, m, d)
}

fn host_of(url: &str) -> Option<String> {
    let u = url::Url::parse(url).ok()?;
    if !matches!(u.scheme(), "http" | "https") {
        return None;
    }
    Some(u.host_str()?.trim_start_matches("www.").to_owned())
}

/// Does `host` fall under one of the focus `sites` (exact or subdomain)?
pub(crate) fn blocked(host: &str, sites: &[String]) -> bool {
    sites.iter().any(|s| {
        let s = s.trim().trim_start_matches("www.").to_lowercase();
        !s.is_empty() && (host == s || host.ends_with(&format!(".{s}")))
    })
}

/// Folder of Markdown notes for profile `key`.
pub(crate) fn notes_dir(key: &str) -> PathBuf {
    if let Some(d) = std::env::var_os("DSURF_NOTES_DIR") {
        return PathBuf::from(d);
    }
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_default();
    let base = home.join("Documents").join("dsurf Notes");
    if key.is_empty() {
        base
    } else {
        let name = prefs::with(|p| {
            p.profiles
                .iter()
                .find(|x| x.id == key)
                .map(|x| x.name.clone())
        })
        .unwrap_or_else(|| key.to_owned());
        base.join(safe_name(&name))
    }
}

/// A file name from a title: letters, digits, spaces, dashes.
fn safe_name(s: &str) -> String {
    let t: String = s
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' {
                c
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let t: String = t.chars().take(60).collect();
    if t.is_empty() { "Untitled".into() } else { t }
}

impl Browser {
    fn tasks_path(&self, key: &str) -> PathBuf {
        self.stores.dir(key).join("dsurf-tasks.json")
    }

    fn time_path(&self, key: &str) -> PathBuf {
        self.stores.dir(key).join("dsurf-time.json")
    }

    pub(super) fn load_tasks(&self, key: &str) -> Vec<Task> {
        if self.stores.dir(key).as_os_str().is_empty() {
            return self.tasks_mem.get(key).cloned().unwrap_or_default();
        }
        std::fs::read(self.tasks_path(key))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    fn save_tasks(&mut self, key: &str, tasks: &[Task]) {
        if self.stores.dir(key).as_os_str().is_empty() {
            self.tasks_mem.insert(key.to_owned(), tasks.to_vec());
            return;
        }
        let p = self.tasks_path(key);
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(&p, serde_json::to_vec(tasks).unwrap_or_default());
    }

    /// Add tasks (Work next steps, the composer); returns how many.
    pub(super) fn add_tasks(&mut self, key: &str, items: Vec<(String, u64, String)>) -> usize {
        let mut tasks = self.load_tasks(key);
        let n = items.len();
        for (id, (text, due, url)) in (now_secs() * 1000 + 1..).zip(items) {
            tasks.push(Task {
                id,
                text: text.chars().take(500).collect(),
                due,
                done: false,
                url,
                created: now_secs(),
                reminded: false,
            });
        }
        self.save_tasks(key, &tasks);
        n
    }

    // ------------------------------------------------ time
    /// Credit the time since the last mark to what was in front, and note
    /// what is in front now (called on tab switches and every tick).
    pub(super) fn time_mark(&mut self, engine: &CefEngine, window: Option<WindowId>) {
        let now = now_secs();
        if let Some((key, host, since)) = self.time_now.current.take() {
            // Long gaps are sleep or idle, not reading.
            let secs = now.saturating_sub(since).min(180);
            if secs > 0 {
                let path = self.time_path(&key);
                if !self.stores.dir(&key).as_os_str().is_empty() {
                    let mut log: TimeLog = std::fs::read(&path)
                        .ok()
                        .and_then(|b| serde_json::from_slice(&b).ok())
                        .unwrap_or_default();
                    *log.days
                        .entry(day_key(now))
                        .or_default()
                        .entry(host)
                        .or_default() += secs;
                    while log.days.len() > 30 {
                        let first = log.days.keys().next().cloned();
                        if let Some(k) = first {
                            log.days.remove(&k);
                        }
                    }
                    let _ = std::fs::write(&path, serde_json::to_vec(&log).unwrap_or_default());
                }
            }
        }
        let Some(w) = window.or_else(|| self.user_window()) else {
            return;
        };
        if Some(w) == self.mcp_window || self.private_windows.contains(&w) {
            return;
        }
        let host = self
            .windows
            .get(&w)
            .and_then(|m| m.active())
            .and_then(|t| engine.tab_state(t).ok())
            .and_then(|s| host_of(&s.current().url));
        if let Some(h) = host {
            self.time_now.current = Some((self.win_profile(w), h, now));
        }
    }

    fn time_report(&self, key: &str) -> Value {
        let log: TimeLog = std::fs::read(self.time_path(key))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let today = day_key(now_secs());
        let mut sites: Vec<(&String, &u64)> = log
            .days
            .get(&today)
            .map(|d| d.iter().collect())
            .unwrap_or_default();
        sites.sort_by(|a, b| b.1.cmp(a.1));
        let week: Vec<Value> = log
            .days
            .iter()
            .rev()
            .take(7)
            .map(|(d, m)| json!({"day": d, "secs": m.values().sum::<u64>()}))
            .collect();
        json!({
            "today": sites.iter().take(12).map(|(h, s)| json!({"host": h, "secs": s})).collect::<Vec<_>>(),
            "total": sites.iter().map(|(_, s)| **s).sum::<u64>(),
            "week": week,
        })
    }

    // ------------------------------------------------ focus
    /// A page loaded during a focus round on a blocked site is replaced by
    /// a pause page.
    pub(super) fn focus_check(&mut self, engine: &mut CefEngine, tab: TabId, url: &str) {
        let Some(f) = self.focus.clone() else { return };
        if now_secs() >= f.until {
            self.focus = None;
            return;
        }
        // Our own pause page: draw it (about:blank is stable once loaded).
        if let Some(host) = url.strip_prefix(FOCUS_PAGE) {
            let mins = f.until.saturating_sub(now_secs()).div_ceil(60);
            let host: String = host
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-')
                .take(80)
                .collect();
            let page = format!(
                "<!doctype html><meta charset=utf-8><title>Focus</title><body style=\"margin:0;height:100vh;display:grid;place-items:center;background:#17151f;color:#ece9f5;font:16px system-ui,'Segoe UI',sans-serif\"><div style=text-align:center><div style=font-size:52px>&#9679;</div><h1 style=font-weight:650>Focus time</h1><p style=opacity:.7>{host} is paused for {mins} more minute{}. Stop the round from Notes &amp; Focus in the sidebar.</p></div>",
                if mins == 1 { "" } else { "s" }
            );
            let html = Value::String(page);
            let expr = format!(
                "(() => {{ if (document.title === 'Focus') return true; document.open(); document.write({html}); document.close(); return true; }})()"
            );
            let _ = engine.devtools_call(tab, "Runtime.evaluate", json!({"expression": expr}));
            return;
        }
        let Some(host) = host_of(url) else { return };
        if !blocked(&host, &f.sites) {
            return;
        }
        if self
            .window_of(tab)
            .is_some_and(|w| Some(w) == self.mcp_window)
        {
            return;
        }
        // Leave the site before it runs; the pause page is drawn on arrival.
        let _ = engine.navigate(tab, &format!("{FOCUS_PAGE}{host}"));
    }

    // ------------------------------------------------ commands
    pub(super) fn run_hub(
        &mut self,
        engine: &mut CefEngine,
        window: WindowId,
        cmd: &str,
        v: &Value,
        tab: Option<TabId>,
    ) -> Option<bool> {
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
        let key = self.win_profile(window);
        Some(match cmd {
            "open_hub" => {
                self.hub_pane = s("pane");
                if engine.dock_page(window).as_deref() == Some("hub.html")
                    && self.hub_pane.is_empty()
                {
                    engine.dock_hide(window);
                } else if engine.dock_page(window).as_deref() == Some("hub.html") {
                    self.push_hub(engine, window);
                } else {
                    engine.dock_show(window, "hub.html", HUB_WIDTH);
                    engine.dock_focus(window);
                }
                self.dirty.insert(window);
                false
            }
            "hub_ready" => {
                self.push_state(engine, window);
                self.push_hub(engine, window);
                false
            }
            // notes
            "note_read" => {
                let path = notes_dir(&key).join(format!("{}.md", safe_name(&s("name"))));
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                let data = json!({"name": safe_name(&s("name")), "text": text});
                engine.dock_execute(
                    window,
                    &format!("window.dsurf && dsurf.note && dsurf.note({data})"),
                );
                false
            }
            "note_save" => {
                let dir = notes_dir(&key);
                let text = s("text");
                let mut name = safe_name(&s("name"));
                if name == "Untitled" {
                    let first = text
                        .lines()
                        .find(|l| !l.trim().is_empty())
                        .unwrap_or("Untitled")
                        .trim_start_matches('#');
                    name = safe_name(first);
                }
                let old = s("old");
                let r = std::fs::create_dir_all(&dir)
                    .and_then(|()| std::fs::write(dir.join(format!("{name}.md")), text.as_bytes()));
                if let Err(e) = r {
                    self.toast(engine, window, &format!("Note not saved: {e}"));
                } else if !old.is_empty() && safe_name(&old) != name {
                    let _ = std::fs::remove_file(dir.join(format!("{}.md", safe_name(&old))));
                }
                engine.dock_execute(
                    window,
                    &format!(
                        "window.dsurf && dsurf.noteSaved && dsurf.noteSaved({})",
                        Value::String(name)
                    ),
                );
                self.push_hub(engine, window);
                false
            }
            "note_delete" => {
                let _ = std::fs::remove_file(
                    notes_dir(&key).join(format!("{}.md", safe_name(&s("name")))),
                );
                self.push_hub(engine, window);
                false
            }
            "notes_folder" => {
                let dir = notes_dir(&key);
                let _ = std::fs::create_dir_all(&dir);
                super::open_folder(&dir);
                false
            }
            "note_from_page" => {
                // A new note quoting the page in front.
                let page = tab
                    .and_then(|t| engine.tab_state(t).ok())
                    .map(|st| (st.current().title.clone(), st.current().url.clone()));
                let (title, url) = page.unwrap_or_default();
                let data = json!({"name": "", "text": format!("# {}\n\n[{}]({url})\n\n", if title.is_empty() { "Note" } else { &title }, if title.is_empty() { &url } else { &title })});
                engine.dock_execute(
                    window,
                    &format!("window.dsurf && dsurf.note && dsurf.note({data})"),
                );
                false
            }
            // tasks
            "task_add" => {
                let text = s("text");
                if text.trim().is_empty() {
                    return Some(false);
                }
                let due = v.get("due").and_then(Value::as_u64).unwrap_or(0);
                let url = if v.get("link").and_then(Value::as_bool).unwrap_or(false) {
                    tab.and_then(|t| engine.tab_state(t).ok())
                        .map(|st| st.current().url.clone())
                        .unwrap_or_default()
                } else {
                    String::new()
                };
                self.add_tasks(&key, vec![(text.trim().to_owned(), due, url)]);
                self.push_hub(engine, window);
                false
            }
            "task_toggle" | "task_delete" | "task_edit" => {
                let id = v.get("id").and_then(Value::as_u64).unwrap_or(0);
                let mut tasks = self.load_tasks(&key);
                match cmd {
                    "task_toggle" => {
                        if let Some(t) = tasks.iter_mut().find(|t| t.id == id) {
                            t.done = !t.done;
                        }
                    }
                    "task_delete" => tasks.retain(|t| t.id != id),
                    _ => {
                        if let Some(t) = tasks.iter_mut().find(|t| t.id == id) {
                            let text = s("text");
                            if !text.trim().is_empty() {
                                t.text = text.trim().chars().take(500).collect();
                            }
                            if let Some(d) = v.get("due").and_then(Value::as_u64) {
                                t.due = d;
                                t.reminded = false;
                            }
                        }
                    }
                }
                self.save_tasks(&key, &tasks);
                self.push_hub(engine, window);
                false
            }
            "tasks_clear_done" => {
                let mut tasks = self.load_tasks(&key);
                tasks.retain(|t| !t.done);
                self.save_tasks(&key, &tasks);
                self.push_hub(engine, window);
                false
            }
            // focus
            "focus_start" => {
                let minutes = v
                    .get("minutes")
                    .and_then(Value::as_u64)
                    .unwrap_or(25)
                    .clamp(1, 240);
                let sites: Vec<String> = v
                    .get("sites")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .map(|x| x.trim().to_lowercase())
                            .filter(|x| !x.is_empty())
                            .take(100)
                            .collect()
                    })
                    .unwrap_or_else(|| prefs::with(|p| p.focus_sites.clone()));
                let _ = prefs::update(|p| p.patch(&json!({"focus_sites": sites.clone()})));
                self.focus = Some(Focus {
                    until: now_secs() + minutes * 60,
                    sites,
                });
                self.toast(engine, window, &format!("Focus for {minutes} minutes"));
                // Pages already open on blocked sites pause too.
                let open: Vec<(TabId, String)> = self
                    .windows
                    .values()
                    .flat_map(|m| m.all_tabs())
                    .filter_map(|t| {
                        engine
                            .tab_state(t)
                            .ok()
                            .map(|st| (t, st.current().url.clone()))
                    })
                    .collect();
                for (t, u) in open {
                    self.focus_check(engine, t, &u);
                }
                self.push_hub(engine, window);
                self.dirty_all_windows();
                false
            }
            "focus_stop" => {
                self.focus = None;
                self.toast(engine, window, "Focus round ended");
                self.push_hub(engine, window);
                self.dirty_all_windows();
                false
            }
            // start page
            "start_ready" => {
                self.push_state(engine, window);
                self.push_start(engine, window);
                false
            }
            _ => return None,
        })
    }

    fn dirty_all_windows(&mut self) {
        let ids: Vec<WindowId> = self.windows.keys().copied().collect();
        self.dirty.extend(ids);
    }

    fn notes_list(&self, key: &str) -> Vec<Value> {
        let dir = notes_dir(key);
        let mut list: Vec<(u64, Value)> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "md"))
            .filter_map(|e| {
                let name = e.path().file_stem()?.to_string_lossy().into_owned();
                let modified = e
                    .metadata()
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_secs());
                let preview: String = std::fs::read_to_string(e.path())
                    .unwrap_or_default()
                    .lines()
                    .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
                    .take(2)
                    .collect::<Vec<_>>()
                    .join(" ")
                    .chars()
                    .take(120)
                    .collect();
                Some((
                    modified,
                    json!({"name": name, "modified": modified, "preview": preview}),
                ))
            })
            .collect();
        list.sort_by_key(|x| std::cmp::Reverse(x.0));
        list.into_iter().take(300).map(|(_, v)| v).collect()
    }

    fn focus_json(&self) -> Value {
        match &self.focus {
            Some(f) if f.until > now_secs() => json!({"until": f.until, "sites": f.sites}),
            _ => json!({"until": 0, "sites": prefs::with(|p| p.focus_sites.clone())}),
        }
    }

    pub(super) fn push_hub(&mut self, engine: &CefEngine, window: WindowId) {
        if engine.dock_page(window).as_deref() != Some("hub.html") {
            return;
        }
        let key = self.win_profile(window);
        let data = json!({
            "pane": std::mem::take(&mut self.hub_pane),
            "notes": self.notes_list(&key),
            "notes_dir": notes_dir(&key).display().to_string(),
            "tasks": self.load_tasks(&key),
            "time": self.time_report(&key),
            "focus": self.focus_json(),
            "now": now_secs(),
        });
        engine.dock_execute(window, &format!("window.dsurf && dsurf.hub({data})"));
    }

    fn push_start(&mut self, engine: &CefEngine, window: WindowId) {
        let key = self.win_profile(window);
        let top = self.stores.get(&key).history.top_sites(8);
        let works: Vec<Value> = self
            .works
            .get(&key)
            .map(|w| {
                w.list
                    .iter()
                    .take(4)
                    .map(|x| json!({"id": x.id, "title": x.title, "status": x.status}))
                    .collect()
            })
            .unwrap_or_default();
        let data = json!({
            "top": top,
            "tasks": self.load_tasks(&key).into_iter().filter(|t| !t.done).collect::<Vec<_>>(),
            "works": works,
            "focus": self.focus_json(),
            "time": self.time_report(&key)["total"],
            "now": now_secs(),
        });
        engine.dock_execute(window, &format!("window.dsurf && dsurf.start({data})"));
    }

    /// Due-task reminders and focus end (periodic tick).
    pub(super) fn hub_tick(&mut self, engine: &mut CefEngine) {
        let now = now_secs();
        if let Some(f) = &self.focus
            && f.until <= now
        {
            self.focus = None;
            if let Some(w) = self.user_window() {
                self.toast(
                    engine,
                    w,
                    "Focus round finished: blocked sites are open again",
                );
            }
        }
        let Some(w) = self.user_window() else { return };
        let mut keys: Vec<String> = vec![String::new()];
        keys.extend(prefs::with(|p| {
            p.profiles.iter().map(|x| x.id.clone()).collect::<Vec<_>>()
        }));
        for key in keys {
            let mut tasks = self.load_tasks(&key);
            let mut changed = false;
            for t in &mut tasks {
                if !t.done && !t.reminded && t.due > 0 && t.due <= now {
                    t.reminded = true;
                    changed = true;
                    self.toast(
                        engine,
                        w,
                        &format!("Task due: {}", t.text.chars().take(60).collect::<String>()),
                    );
                }
            }
            if changed {
                self.save_tasks(&key, &tasks);
            }
        }
        self.time_mark(engine, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_and_focus_hosts() {
        assert_eq!(day_key(0), "1970-01-01");
        assert_eq!(day_key(1_764_633_600), "2025-12-02");
        let sites = vec!["youtube.com".to_owned(), "x.com".to_owned()];
        assert!(blocked("youtube.com", &sites));
        assert!(blocked("m.youtube.com", &sites));
        assert!(!blocked("notyoutube.com", &sites));
        assert_eq!(
            safe_name("Call Anna: tomorrow/3pm?"),
            "Call Anna tomorrow 3pm"
        );
    }
}
