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

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;

use dsurf_engine::{Engine, TabId, WindowId};
use dsurf_engine_tauri::WebEngine;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Browser, now_secs};
use crate::prefs;

pub(super) const HUB_WIDTH: i32 = 380;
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
    /// Custom list ("" = Inbox).
    #[serde(default)]
    pub list: String,
    /// 0 none, 1 low, 2 medium, 3 high.
    #[serde(default)]
    pub priority: u8,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Details (Markdown).
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub subtasks: Vec<Subtask>,
    /// "", "daily", "weekdays", "weekly" or "monthly".
    #[serde(default)]
    pub repeat: String,
    /// Manual order (smaller first); 0 = by creation.
    #[serde(default)]
    pub order: f64,
    /// When it was completed (Unix seconds).
    #[serde(default)]
    pub completed: u64,
    /// What happened to it: (Unix seconds, event), newest last.
    #[serde(default)]
    pub history: Vec<(u64, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Subtask {
    pub id: u64,
    pub text: String,
    #[serde(default)]
    pub done: bool,
}

/// A custom task list.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct TaskList {
    pub name: String,
    #[serde(default)]
    pub color: String,
}

const TASK_HISTORY_KEEP: usize = 20;
const REPEATS: [&str; 5] = ["", "daily", "weekdays", "weekly", "monthly"];

impl Task {
    fn log(&mut self, what: &str) {
        self.history.push((now_secs(), what.to_owned()));
        if self.history.len() > TASK_HISTORY_KEEP {
            self.history.remove(0);
        }
    }

    /// Apply edits from the UI. Unknown keys are ignored; text is capped.
    fn patch(&mut self, p: &Value) {
        let txt = |k: &str, max: usize| {
            p.get(k)
                .and_then(Value::as_str)
                .map(|s| s.trim().chars().take(max).collect::<String>())
        };
        if let Some(t) = txt("text", 500).filter(|t| !t.is_empty()) {
            self.text = t;
        }
        if let Some(d) = p.get("due").and_then(Value::as_u64)
            && d != self.due
        {
            self.due = d;
            self.reminded = false;
            self.log(if d == 0 {
                "Date removed"
            } else {
                "Date changed"
            });
        }
        if let Some(l) = txt("list", 60) {
            self.list = l;
        }
        if let Some(n) = p.get("priority").and_then(Value::as_u64) {
            self.priority = n.min(3) as u8;
        }
        if let Some(a) = p.get("tags").and_then(Value::as_array) {
            self.tags = clean_tags(a.iter().filter_map(Value::as_str));
        }
        if let Some(n) = p.get("notes").and_then(Value::as_str) {
            self.notes = n.chars().take(20_000).collect();
        }
        if let Some(r) = txt("repeat", 12).filter(|r| REPEATS.contains(&r.as_str())) {
            self.repeat = r;
        }
        if let Some(o) = p
            .get("order")
            .and_then(Value::as_f64)
            .filter(|o| o.is_finite())
        {
            self.order = o;
        }
        if let Some(a) = p.get("subtasks").and_then(Value::as_array) {
            self.subtasks = a
                .iter()
                .filter_map(|x| {
                    Some(Subtask {
                        id: x.get("id").and_then(Value::as_u64)?,
                        text: x.get("text")?.as_str()?.trim().chars().take(300).collect(),
                        done: x.get("done").and_then(Value::as_bool).unwrap_or(false),
                    })
                })
                .filter(|x| !x.text.is_empty())
                .take(100)
                .collect();
        }
        if let Some(u) = p.get("url").and_then(Value::as_str) {
            self.url = u.chars().take(2000).collect();
        }
    }

    /// Mark done or open again. A repeating task moves to `next_due` (the
    /// page works it out in local time) and stays open.
    fn toggle(&mut self, next_due: Option<u64>) {
        if !self.done
            && !self.repeat.is_empty()
            && let Some(next) = next_due
        {
            self.due = next;
            self.reminded = false;
            self.completed = now_secs();
            for s in &mut self.subtasks {
                s.done = false;
            }
            self.log("Completed; next one scheduled");
            return;
        }
        self.done = !self.done;
        self.completed = if self.done { now_secs() } else { 0 };
        self.log(if self.done { "Completed" } else { "Reopened" });
    }
}

/// Tags without `#`, lower case, unique, at most 20.
fn clean_tags<'a>(raw: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in raw {
        let t: String = t
            .trim()
            .trim_start_matches('#')
            .to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '/'))
            .take(40)
            .collect();
        if !t.is_empty() && !out.contains(&t) && out.len() < 20 {
            out.push(t);
        }
    }
    out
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

    fn lists_path(&self, key: &str) -> PathBuf {
        self.stores.dir(key).join("dsurf-task-lists.json")
    }

    fn load_lists(&self, key: &str) -> Vec<TaskList> {
        std::fs::read(self.lists_path(key))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    fn save_lists(&self, key: &str, lists: &[TaskList]) {
        if self.stores.dir(key).as_os_str().is_empty() {
            return;
        }
        let p = self.lists_path(key);
        crate::bgwrite::save(&p, &serde_json::to_vec(lists).unwrap_or_default());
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
        crate::bgwrite::save(&p, &serde_json::to_vec(tasks).unwrap_or_default());
    }

    /// Delete the tasks that `gone` picks, with Undo.
    fn drop_tasks(
        &mut self,
        engine: &WebEngine,
        window: WindowId,
        key: &str,
        tasks: Vec<Task>,
        gone: impl Fn(&Task) -> bool,
    ) {
        let (out, keep): (Vec<_>, Vec<_>) =
            tasks.into_iter().enumerate().partition(|(_, t)| gone(t));
        let keep: Vec<Task> = keep.into_iter().map(|(_, t)| t).collect();
        self.save_tasks(key, &keep);
        self.push_hub(engine, window);
        let text = match &out[..] {
            [] => return,
            [(_, t)] => format!("Deleted “{}”", t.text.chars().take(60).collect::<String>()),
            many => format!("Deleted {} tasks", many.len()),
        };
        self.toast_undo(
            engine,
            window,
            &text,
            super::undo::Undo::Tasks(key.to_owned(), out),
        );
    }

    /// Undo of [`Browser::drop_tasks`].
    pub(super) fn put_back_tasks(
        &mut self,
        engine: &WebEngine,
        window: WindowId,
        key: &str,
        gone: Vec<(usize, Task)>,
    ) {
        let mut tasks = self.load_tasks(key);
        for (i, t) in gone {
            if !tasks.iter().any(|x| x.id == t.id) {
                tasks.insert(i.min(tasks.len()), t);
            }
        }
        self.save_tasks(key, &tasks);
        self.push_hub(engine, window);
        self.push_start(engine, window);
    }

    /// Add tasks (Work next steps, the composer); returns how many.
    pub(super) fn add_tasks(&mut self, key: &str, items: Vec<(String, u64, String)>) -> usize {
        let n = items.len();
        self.add_tasks_with(key, items, &Value::Null);
        n
    }

    /// Add tasks with extra fields from `extra` (list, priority, tags…);
    /// returns the new ids.
    fn add_tasks_with(
        &mut self,
        key: &str,
        items: Vec<(String, u64, String)>,
        extra: &Value,
    ) -> Vec<u64> {
        let mut tasks = self.load_tasks(key);
        // Unique even when two adds land in the same millisecond.
        let base = (now_secs() * 1000 + 1).max(tasks.iter().map(|t| t.id + 1).max().unwrap_or(0));
        let mut ids = Vec::new();
        for (id, (text, due, url)) in (base..).zip(items) {
            let mut t = Task {
                id,
                text: text.chars().take(500).collect(),
                due,
                done: false,
                url,
                created: now_secs(),
                reminded: false,
                list: String::new(),
                priority: 0,
                tags: Vec::new(),
                notes: String::new(),
                subtasks: Vec::new(),
                repeat: String::new(),
                order: 0.0,
                completed: 0,
                history: Vec::new(),
            };
            if extra.is_object() {
                t.patch(extra);
            }
            t.log("Created");
            ids.push(id);
            tasks.push(t);
        }
        self.save_tasks(key, &tasks);
        ids
    }

    // ------------------------------------------------ time
    /// Credit the time since the last mark to what was in front, and note
    /// what is in front now (called on tab switches and every tick).
    pub(super) fn time_mark(&mut self, engine: &WebEngine, window: Option<WindowId>) {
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
                    crate::bgwrite::save(&path, &serde_json::to_vec(&log).unwrap_or_default());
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

    pub(super) fn time_report(&self, key: &str) -> Value {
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
    pub(super) fn focus_check(&mut self, engine: &mut WebEngine, tab: TabId, url: &str) {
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
        engine: &mut WebEngine,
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
                    engine.dock_focus_soon(window);
                    if !prefs::with(|p| p.hub_used) {
                        prefs::update(|p| p.hub_used = true);
                    }
                    // The hub keeps its view while hidden: bring it up to
                    // date (the first time, it asks itself once loaded).
                    self.push_hub(engine, window);
                }
                self.dirty.insert(window);
                false
            }
            // The panel opened where it was asked to.
            "hub_seen" => {
                self.hub_pane.clear();
                self.hub_note = Value::Null;
                false
            }
            "hub_ready" => {
                self.push_state(engine, window);
                self.push_hub(engine, window);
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
                let extra = v.get("extra").cloned().unwrap_or(Value::Null);
                self.add_tasks_with(&key, vec![(text.trim().to_owned(), due, url)], &extra);
                self.push_hub(engine, window);
                false
            }
            "task_update" => {
                let id = v.get("id").and_then(Value::as_u64).unwrap_or(0);
                let mut tasks = self.load_tasks(&key);
                if let Some(t) = tasks.iter_mut().find(|t| t.id == id) {
                    t.patch(v.get("patch").unwrap_or(&Value::Null));
                }
                self.save_tasks(&key, &tasks);
                self.push_hub(engine, window);
                false
            }
            "task_lists_save" => {
                let lists: Vec<TaskList> = v
                    .get("lists")
                    .and_then(|l| serde_json::from_value(l.clone()).ok())
                    .unwrap_or_default();
                let mut seen = HashSet::new();
                let lists: Vec<TaskList> = lists
                    .into_iter()
                    .map(|l| TaskList {
                        name: l.name.trim().chars().take(60).collect(),
                        color: l.color.chars().take(9).collect(),
                    })
                    .filter(|l| !l.name.is_empty() && seen.insert(l.name.clone()))
                    .take(50)
                    .collect();
                // A renamed or removed list: its tasks follow or go to the Inbox.
                if let Some(from) = v.get("rename_from").and_then(Value::as_str) {
                    let to = v.get("rename_to").and_then(Value::as_str).unwrap_or("");
                    let mut tasks = self.load_tasks(&key);
                    for t in tasks.iter_mut().filter(|t| t.list == from) {
                        t.list = to.to_owned();
                    }
                    self.save_tasks(&key, &tasks);
                }
                self.save_lists(&key, &lists);
                self.push_hub(engine, window);
                false
            }
            "open_tasks" => {
                self.open_page_tab(engine, window, "tasks.html");
                false
            }
            "tasks_ready" => {
                self.push_state(engine, window);
                self.push_hub(engine, window);
                false
            }
            "task_toggle" | "task_delete" | "task_edit" => {
                let id = v.get("id").and_then(Value::as_u64).unwrap_or(0);
                let mut tasks = self.load_tasks(&key);
                match cmd {
                    "task_toggle" => {
                        let next = v.get("next_due").and_then(Value::as_u64);
                        if let Some(t) = tasks.iter_mut().find(|t| t.id == id) {
                            t.toggle(next);
                        }
                    }
                    "task_delete" => {
                        self.drop_tasks(engine, window, &key, tasks, |t| t.id == id);
                        return Some(false);
                    }
                    _ => {
                        if let Some(t) = tasks.iter_mut().find(|t| t.id == id) {
                            let text = s("text");
                            if !text.trim().is_empty() {
                                t.text = text.trim().chars().take(500).collect();
                            }
                            if let Some(d) = v.get("due").and_then(Value::as_u64) {
                                t.patch(&json!({ "due": d }));
                            }
                        }
                    }
                }
                self.save_tasks(&key, &tasks);
                self.push_hub(engine, window);
                false
            }
            "tasks_clear_done" => {
                let tasks = self.load_tasks(&key);
                self.drop_tasks(engine, window, &key, tasks, |t| t.done);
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
                engine.prepared_execute(window, &self.state_script(engine, window));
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

    fn focus_json(&self) -> Value {
        match &self.focus {
            Some(f) if f.until > now_secs() => json!({"until": f.until, "sites": f.sites}),
            _ => json!({"until": 0, "sites": prefs::with(|p| p.focus_sites.clone())}),
        }
    }

    pub(super) fn push_hub(&mut self, engine: &WebEngine, window: WindowId) {
        if engine.dock_page(window).as_deref() != Some("hub.html")
            && !self.page_open(engine, window, "tasks.html")
            && !self.page_open(engine, window, "notes.html")
        {
            return;
        }
        let key = self.win_profile(window);
        let data = json!({
            "pane": self.hub_pane,
            "note": self.hub_note,
            "notes": self.notes_list(&key),
            "folders": self.note_folders(&key),
            "notes_dir": notes_dir(&key).display().to_string(),
            "tasks": self.load_tasks(&key),
            "lists": self.load_lists(&key),
            "time": self.time_report(&key),
            "focus": self.focus_json(),
            "now": now_secs(),
        });
        engine.dock_execute(window, &format!("window.dsurf && dsurf.hub({data})"));
    }

    pub(super) fn push_start(&mut self, engine: &WebEngine, window: WindowId) {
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
        let recent: Vec<Value> = self
            .stores
            .get(&key)
            .history
            .recent(24)
            .into_iter()
            .filter(|v| v.url.starts_with("http"))
            .take(6)
            .map(|v| json!({"url": v.url, "title": v.title, "last": v.last}))
            .collect();
        let notes: Vec<Value> = self.notes_list(&key).into_iter().take(4).collect();
        let space = self
            .windows
            .get(&window)
            .map(|m| m.workspace().name.clone())
            .unwrap_or_default();
        // Each site's own icon where dsurf has seen it (many sites keep it
        // somewhere other than /favicon.ico).
        let icons = {
            let hosts: Vec<String> = top
                .iter()
                .map(|t| t.url.as_str())
                .chain(recent.iter().filter_map(|r| r["url"].as_str()))
                .filter_map(host_of)
                .collect();
            self.stores
                .get(&key)
                .favicons_for(hosts.iter().map(String::as_str))
        };
        let data = json!({
            "top": top,
            "recent": recent,
            "icons": icons,
            "notes": notes,
            "space": space,
            "tasks": self.load_tasks(&key).into_iter().filter(|t| !t.done).collect::<Vec<_>>(),
            "works": works,
            "focus": self.focus_json(),
            "time": self.time_report(&key)["total"],
            "now": now_secs(),
        });
        let script = format!("window.dsurf && dsurf.start({data})");
        engine.dock_execute(window, &script);
        engine.prepared_execute(window, &script);
    }

    /// Due-task reminders and focus end (periodic tick).
    pub(super) fn hub_tick(&mut self, engine: &mut WebEngine) {
        let now = now_secs();
        // In a call: focus and task alerts come when it is over.
        let quiet = self.quiet_now(engine);
        if !quiet
            && let Some(f) = &self.focus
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
        self.note_index_tick();
        self.backup_tick();
        let Some(w) = self.user_window() else { return };
        self.tell_restored(engine, w);
        let mut keys: Vec<String> = vec![String::new()];
        keys.extend(prefs::with(|p| {
            p.profiles.iter().map(|x| x.id.clone()).collect::<Vec<_>>()
        }));
        if quiet {
            keys.clear();
        }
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

    fn task() -> Task {
        serde_json::from_value(json!({"id": 1, "text": "old format"})).expect("old tasks load")
    }

    #[test]
    fn task_patch_and_repeat() {
        let mut t = task();
        assert!(t.tags.is_empty() && t.list.is_empty() && t.priority == 0);
        t.patch(&json!({
            "text": "  Write report  ", "priority": 9, "tags": ["#Work", "work", "q4 plan!"],
            "list": "Office", "repeat": "weekly", "due": 100,
            "subtasks": [{"id": 1, "text": "outline"}, {"id": 2, "text": "  "}],
        }));
        assert_eq!(t.text, "Write report");
        assert_eq!(t.priority, 3);
        assert_eq!(t.tags, ["work", "q4plan"]);
        assert_eq!(
            (t.list.as_str(), t.repeat.as_str(), t.due),
            ("Office", "weekly", 100)
        );
        assert_eq!(t.subtasks.len(), 1);
        t.patch(&json!({"repeat": "hourly"}));
        assert_eq!(t.repeat, "weekly", "unknown repeat ignored");
        // Completing a repeating task moves it to the next date, still open.
        t.subtasks[0].done = true;
        t.toggle(Some(700));
        assert!(!t.done);
        assert_eq!(t.due, 700);
        assert!(!t.subtasks[0].done);
        // Without a repeat it is simply done, and can be reopened.
        t.repeat.clear();
        t.toggle(None);
        assert!(t.done && t.completed > 0);
        t.toggle(None);
        assert!(!t.done && t.completed == 0);
        assert!(t.history.iter().any(|(_, w)| w == "Reopened"));
    }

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
