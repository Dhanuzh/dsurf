//! Calendar in the sidebar: subscribed ICS links (Outlook, Google, iCloud
//! "publish" / "secret address" links). dsurf fetches them (pages cannot,
//! cross-origin), keeps a copy per profile, and hands the events to the
//! sidebar and the Calendar page, which expand repeats in the browser
//! (it knows every time zone).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Browser, TabId, WebEngine, WindowId};
use crate::agent_host::Op;

/// How often subscribed calendars are fetched again.
const REFRESH_MS: u64 = 15 * 60 * 1000;
/// Most calendars per profile.
const MAX_CALENDARS: usize = 12;
/// Largest calendar file accepted.
const MAX_BYTES: u64 = 20 * 1024 * 1024;
/// Colours given to new calendars in turn.
const COLORS: &[&str] = &[
    "#4f8cff", "#e5484d", "#30a46c", "#f5a524", "#8e4ec6", "#12a594", "#d6409f", "#978365",
];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct CalLink {
    pub id: String,
    pub name: String,
    pub url: String,
    pub color: String,
    /// Unix seconds of the last good fetch.
    #[serde(default)]
    pub fetched: u64,
    /// Why the last fetch failed ("" = it worked).
    #[serde(default)]
    pub error: String,
}

/// `webcal://` → `https://`; only http(s) links are fetched.
pub(super) fn normalize_url(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let url = if let Some(rest) = raw.strip_prefix("webcal://") {
        format!("https://{rest}")
    } else if let Some(rest) = raw.strip_prefix("webcals://") {
        format!("https://{rest}")
    } else {
        raw.to_owned()
    };
    let parsed = url::Url::parse(&url).ok()?;
    (matches!(parsed.scheme(), "https" | "http") && parsed.host_str().is_some()).then_some(url)
}

/// A name for a calendar from its link (the host, e.g. "outlook.office365.com").
fn name_from_url(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|u| {
            u.host_str()
                .map(|h| h.trim_start_matches("www.").to_owned())
        })
        .unwrap_or_else(|| "Calendar".into())
}

/// The calendar's title from the file (`X-WR-CALNAME`), if any.
fn calname(ics: &str) -> Option<String> {
    ics.lines()
        .find_map(|l| l.strip_prefix("X-WR-CALNAME:"))
        .map(|n| n.trim().replace("\\,", ",").replace("\\;", ";"))
        .filter(|n| !n.is_empty())
}

/// Days since 1970-01-01 → (year, month, day) (proleptic Gregorian).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

/// `YYYYMMDD` as a number for the day `days` after 1970-01-01.
pub(crate) fn ymd(days: i64) -> u32 {
    let (y, m, d) = civil(days);
    (y.clamp(0, 9999) as u32) * 10_000 + m * 100 + d
}

/// The `YYYYMMDD` an ICS property value starts with.
fn date_of(value: &str) -> Option<u32> {
    let digits: String = value.chars().take(8).collect();
    (digits.len() == 8).then(|| digits.parse().ok()).flatten()
}

/// Value of property `name` in an unfolded VEVENT block (params dropped).
fn prop<'a>(block: &'a [&'a str], name: &str) -> Option<&'a str> {
    block.iter().find_map(|l| {
        let (head, value) = l.split_once(':')?;
        let key = head.split(';').next()?;
        key.eq_ignore_ascii_case(name).then_some(value)
    })
}

/// Only what the sidebar and the page can show: events from a few days
/// ago to `ahead_days` on, and repeating ones still going. Big work
/// calendars hold years of meetings; this keeps the hand-over small.
pub(super) fn trim_ics(ics: &str, today_days: i64, ahead_days: i64) -> String {
    let from = ymd(today_days - 3);
    let to = ymd(today_days + ahead_days);
    let unfolded = ics
        .replace("\r\n", "\n")
        .replace("\n ", "")
        .replace("\n\t", "");
    let mut out = String::from("BEGIN:VCALENDAR\n");
    if let Some(n) = unfolded.lines().find(|l| l.starts_with("X-WR-CALNAME:")) {
        out.push_str(n);
        out.push('\n');
    }
    let mut block: Vec<&str> = Vec::new();
    let mut inside = false;
    for line in unfolded.lines() {
        if line == "BEGIN:VEVENT" {
            inside = true;
            block.clear();
        }
        if inside {
            block.push(line);
        }
        if line == "END:VEVENT" && inside {
            inside = false;
            let start = prop(&block, "DTSTART").and_then(date_of).unwrap_or(0);
            let keep = match prop(&block, "RRULE") {
                // Repeats: kept unless they ended before the window.
                Some(rule) => {
                    let until = rule
                        .split(';')
                        .find_map(|p| p.strip_prefix("UNTIL="))
                        .and_then(date_of);
                    start <= to && until.is_none_or(|u| u >= from)
                }
                None => {
                    let moved = prop(&block, "RECURRENCE-ID").and_then(date_of);
                    let end = prop(&block, "DTEND").and_then(date_of).unwrap_or(start);
                    (start <= to && end >= from) || moved.is_some_and(|d| d >= from && d <= to)
                }
            };
            if keep {
                for l in &block {
                    out.push_str(l);
                    out.push('\n');
                }
            }
        }
    }
    out.push_str("END:VCALENDAR\n");
    out
}

/// Unix seconds as an ICS UTC time (`20261214T093000Z`).
pub(crate) fn ics_utc(secs: u64) -> String {
    let (y, m, d) = civil((secs / 86_400) as i64);
    let s = secs % 86_400;
    format!(
        "{y:04}{m:02}{d:02}T{:02}{:02}{:02}Z",
        s / 3600,
        s / 60 % 60,
        s % 60
    )
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Fetch one calendar link (worker thread).
fn fetch(url: &str) -> Result<String, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(30)))
        .user_agent("dsurf-calendar")
        .build()
        .into();
    let mut resp = agent.get(url).call().map_err(|e| match e {
        ureq::Error::StatusCode(401 | 403) => "the link is private or expired".to_owned(),
        ureq::Error::StatusCode(404) => "the link was not found".to_owned(),
        ureq::Error::StatusCode(c) => format!("the server answered {c}"),
        _ => "could not reach the server".to_owned(),
    })?;
    let text = resp
        .body_mut()
        .with_config()
        .limit(MAX_BYTES)
        .read_to_string()
        .map_err(|_| "the calendar is too large or unreadable".to_owned())?;
    if !text.contains("BEGIN:VCALENDAR") {
        return Err("that link is not a calendar (ICS) file".into());
    }
    Ok(text)
}

impl Browser {
    fn cal_dir(&self, key: &str) -> PathBuf {
        let dir = self.stores.dir(key);
        if dir.as_os_str().is_empty() {
            std::env::temp_dir()
                .join(format!("dsurf-calendar-{}", std::process::id()))
                .join(if key.is_empty() { "default" } else { key })
        } else {
            dir.join("dsurf-calendars")
        }
    }

    fn cal_load(&self, key: &str) -> Vec<CalLink> {
        std::fs::read(self.cal_dir(key).join("calendars.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    fn cal_save(&self, key: &str, list: &[CalLink]) {
        let dir = self.cal_dir(key);
        let _ = std::fs::create_dir_all(&dir);
        let tmp = dir.join("calendars.json.tmp");
        if std::fs::write(&tmp, serde_json::to_vec_pretty(list).unwrap_or_default()).is_ok() {
            let _ = std::fs::rename(&tmp, dir.join("calendars.json"));
        }
    }

    fn cal_file(dir: &Path, id: &str) -> PathBuf {
        dir.join(format!("{id}.ics"))
    }

    /// Profiles with an open, non-private window, and one such window each.
    fn cal_profiles(&self) -> Vec<(String, WindowId)> {
        let mut out: Vec<(String, WindowId)> = Vec::new();
        let mut windows: Vec<WindowId> = self.windows.keys().copied().collect();
        windows.sort_by_key(|w| w.0);
        for w in windows {
            if self.private_windows.contains(&w) {
                continue;
            }
            let key = self.win_profile(w);
            if !out.iter().any(|(k, _)| *k == key) {
                out.push((key, w));
            }
        }
        out
    }

    /// Send profile `key`'s calendars (events trimmed to the next weeks)
    /// to the sidebar and Calendar pages of its windows.
    pub(super) fn cal_push(&self, engine: &WebEngine, key: &str) {
        let dir = self.cal_dir(key);
        let today = (now_secs() / 86_400) as i64;
        let cals: Vec<Value> = self
            .cal_load(key)
            .into_iter()
            .map(|c| {
                let ics = std::fs::read_to_string(Self::cal_file(&dir, &c.id))
                    .map(|t| trim_ics(&t, today, 62))
                    .unwrap_or_default();
                json!({
                    "id": c.id, "name": c.name, "color": c.color, "url": c.url,
                    "fetched": c.fetched, "error": c.error, "ics": ics,
                })
            })
            .collect();
        let js = format!(
            "window.dsurf && dsurf.calendar && dsurf.calendar({})",
            json!({ "calendars": cals })
        );
        let windows: Vec<WindowId> = self
            .windows
            .keys()
            .copied()
            .filter(|w| !self.private_windows.contains(w) && self.win_profile(*w) == key)
            .collect();
        for w in windows {
            engine.ui_execute(w, &js);
            engine.dock_execute(w, &js);
        }
    }

    /// Fetch calendars of profile `key` (all, or just `only`) off the UI thread.
    fn cal_fetch(&self, key: &str, only: Option<&str>) {
        let jobs: Vec<(String, String)> = self
            .cal_load(key)
            .into_iter()
            .filter(|c| only.is_none_or(|id| id == c.id))
            .map(|c| (c.id, c.url))
            .collect();
        if jobs.is_empty() {
            return;
        }
        let key = key.to_owned();
        let _ = std::thread::Builder::new()
            .name("dsurf-calendar".into())
            .spawn(move || {
                for (id, url) in jobs {
                    let result = fetch(&url);
                    crate::agent_host::post(Op::CalendarFetched {
                        key: key.clone(),
                        id,
                        result,
                    });
                }
            });
    }

    /// Every 15 minutes: fetch every profile's calendars again.
    pub(super) fn cal_refresh_all(&mut self) {
        dsurf_engine_tauri::post_ui_delayed(REFRESH_MS, || {
            crate::browser::on_op(Op::CalendarRefresh);
        });
        for (key, _) in self.cal_profiles() {
            self.cal_fetch(&key, None);
        }
    }

    pub(super) fn on_cal_fetched(
        &mut self,
        engine: &mut WebEngine,
        key: &str,
        id: &str,
        result: Result<String, String>,
    ) {
        let mut list = self.cal_load(key);
        let Some(c) = list.iter_mut().find(|c| c.id == id) else {
            return; // removed meanwhile
        };
        match result {
            Ok(text) => {
                let dir = self.cal_dir(key);
                let _ = std::fs::create_dir_all(&dir);
                let _ = std::fs::write(Self::cal_file(&dir, id), &text);
                // A link added without a name takes the calendar's own.
                if c.fetched == 0
                    && c.name == name_from_url(&c.url)
                    && let Some(n) = calname(&text)
                {
                    c.name = n.chars().take(60).collect();
                }
                c.fetched = now_secs();
                c.error.clear();
            }
            Err(e) => {
                crate::log(&format!("dsurf: calendar {id}: {e}"));
                c.error = e;
            }
        }
        self.cal_save(key, &list);
        self.cal_push(engine, key);
    }

    pub(super) fn run_calendar(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        cmd: &str,
        v: &Value,
        _tab: Option<TabId>,
    ) -> Option<bool> {
        let s = |k: &str| {
            v.get(k)
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_owned()
        };
        let key = self.win_profile(window);
        Some(match cmd {
            "open_calendar" => {
                self.open_page_tab(engine, window, "calendar.html");
                false
            }
            "calendar_get" => {
                if !self.private_windows.contains(&window) {
                    self.cal_push(engine, &key);
                }
                false
            }
            "calendar_add" => {
                if self.private_windows.contains(&window) {
                    self.toast(engine, window, "Calendars are not kept in private windows");
                    return Some(false);
                }
                let Some(url) = normalize_url(&s("url")) else {
                    self.toast(
                        engine,
                        window,
                        "Paste a calendar link starting with https:// or webcal://",
                    );
                    return Some(false);
                };
                let mut list = self.cal_load(&key);
                if list.iter().any(|c| c.url == url) {
                    self.toast(engine, window, "That calendar is already added");
                    return Some(false);
                }
                if list.len() >= MAX_CALENDARS {
                    self.toast(engine, window, "That is the most calendars dsurf keeps");
                    return Some(false);
                }
                let mut name: String = s("name").chars().take(60).collect();
                if name.is_empty() {
                    name = name_from_url(&url);
                }
                let mut raw = [0u8; 6];
                let _ = getrandom::fill(&mut raw);
                let id: String = raw.iter().map(|b| format!("{b:02x}")).collect();
                let color = COLORS[list.len() % COLORS.len()].to_owned();
                list.push(CalLink {
                    id: id.clone(),
                    name,
                    url,
                    color,
                    ..CalLink::default()
                });
                self.cal_save(&key, &list);
                self.cal_push(engine, &key);
                self.cal_fetch(&key, Some(&id));
                false
            }
            "calendar_remove" => {
                let id = s("id");
                let mut list = self.cal_load(&key);
                list.retain(|c| c.id != id);
                self.cal_save(&key, &list);
                if !id.is_empty() && id.chars().all(|c| c.is_ascii_hexdigit()) {
                    let _ = std::fs::remove_file(Self::cal_file(&self.cal_dir(&key), &id));
                }
                self.cal_push(engine, &key);
                false
            }
            "calendar_update" => {
                let id = s("id");
                let mut list = self.cal_load(&key);
                if let Some(c) = list.iter_mut().find(|c| c.id == id) {
                    let name: String = s("name").chars().take(60).collect();
                    if !name.is_empty() {
                        c.name = name;
                    }
                    let color = s("color");
                    if color.len() == 7
                        && color.starts_with('#')
                        && color[1..].chars().all(|c| c.is_ascii_hexdigit())
                    {
                        c.color = color;
                    }
                }
                self.cal_save(&key, &list);
                self.cal_push(engine, &key);
                false
            }
            "calendar_refresh" => {
                self.cal_fetch(&key, None);
                false
            }
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links() {
        assert_eq!(
            normalize_url(" webcal://p01-caldav.icloud.com/published/2/abc ").as_deref(),
            Some("https://p01-caldav.icloud.com/published/2/abc")
        );
        assert!(
            normalize_url("https://outlook.office365.com/owa/calendar/x/reachcalendar.ics")
                .is_some()
        );
        assert!(normalize_url("file:///C:/cal.ics").is_none());
        assert!(normalize_url("javascript:alert(1)").is_none());
        assert_eq!(
            name_from_url("https://www.example.com/a.ics"),
            "example.com"
        );
    }

    #[test]
    fn days_to_dates() {
        assert_eq!(ymd(0), 19_700_101);
        assert_eq!(ymd(20_799), 20_261_212);
        assert_eq!(ymd(11_016), 20_000_229);
        assert_eq!(
            ics_utc(20_799 * 86_400 + 9 * 3600 + 30 * 60 + 5),
            "20261212T093005Z"
        );
    }

    #[test]
    fn trims_to_the_coming_weeks() {
        let today = 20_799; // 2026-12-12
        let ics = "BEGIN:VCALENDAR\r\nX-WR-CALNAME:Work\r\n\
BEGIN:VEVENT\r\nUID:old\r\nDTSTART:20200101T090000Z\r\nSUMMARY:Old\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:soon\r\nDTSTART;TZID=India Standard Time:20261214T100000\r\nSUMMARY:Soon wi\r\n th a fold\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:far\r\nDTSTART:20280101T090000Z\r\nSUMMARY:Far\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:weekly\r\nDTSTART:20240101T090000Z\r\nRRULE:FREQ=WEEKLY;BYDAY=MO\r\nSUMMARY:Standup\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:ended\r\nDTSTART:20240101T090000Z\r\nRRULE:FREQ=WEEKLY;UNTIL=20250101T000000Z\r\nSUMMARY:Ended\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:allday\r\nDTSTART;VALUE=DATE:20261210\r\nDTEND;VALUE=DATE:20261211\r\nSUMMARY:Two days ago\r\nEND:VEVENT\r\n\
END:VCALENDAR\r\n";
        let out = trim_ics(ics, today, 62);
        assert!(out.contains("X-WR-CALNAME:Work"));
        assert!(out.contains("SUMMARY:Soon with a fold"), "{out}");
        assert!(out.contains("SUMMARY:Standup"));
        assert!(out.contains("SUMMARY:Two days ago"));
        assert!(!out.contains("SUMMARY:Old"));
        assert!(!out.contains("SUMMARY:Far"));
        assert!(!out.contains("SUMMARY:Ended"));
        assert_eq!(calname(ics).as_deref(), Some("Work"));
    }
}
