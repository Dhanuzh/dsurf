//! The working day: a note for each meeting you join, alerts that wait
//! until a call is over, and a page that sums the day up.

use super::notes::{notes_file, safe_segment};
use super::*;

/// Folder of the meeting notes.
const FOLDER: &str = "Meetings";

/// The start of a meeting's note. The link comes first: the note shows up
/// next to the call's own page.
fn meeting_text(title: &str, when: &str, link: &str, place: &str, people: &[String]) -> String {
    let mut t = format!("# {title}\n\n{link}\n\n**When:** {when}\n");
    if !place.is_empty() && !place.contains(link) {
        t.push_str(&format!("**Where:** {place}\n"));
    }
    if !people.is_empty() {
        t.push_str(&format!("**People:** {}\n", people.join(", ")));
    }
    t.push_str("\n## Notes\n\n\n## To do\n\n- [ ] \n");
    t
}

/// One line of plain text, not too long.
fn line(v: &Value, most: usize) -> String {
    v.as_str()
        .unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(most)
        .collect()
}

impl Browser {
    /// Whether any tab is in a call: alerts wait until it is over.
    pub(super) fn quiet_now(&self, engine: &WebEngine) -> bool {
        crate::prefs::with(|p| p.call_quiet)
            && self
                .windows
                .values()
                .any(|m| m.all_tabs().iter().any(|t| engine.is_in_call(*t)))
    }

    /// `None` = not one of these commands.
    pub(super) fn run_day(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        cmd: &str,
        v: &Value,
        tab: Option<TabId>,
    ) -> Option<bool> {
        Some(match cmd {
            // Join a meeting: its page, and a note for it beside the page.
            "meeting_join" => {
                let link = vs(v, "url");
                self.run_panel(
                    engine,
                    window,
                    "open_url",
                    &json!({"url": link, "new_tab": true}),
                    tab,
                );
                if !crate::prefs::with(|p| p.meeting_notes) || !link.starts_with("https://") {
                    return Some(true);
                }
                let title = line(&v["title"], 80);
                let title = if title.is_empty() {
                    "Meeting".to_owned()
                } else {
                    title
                };
                let people: Vec<String> = v["people"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|p| line(p, 60))
                    .filter(|p| !p.is_empty())
                    .take(40)
                    .collect();
                let day = line(&v["day"], 10);
                let name = format!("{FOLDER}/{}", safe_segment(format!("{day} {title}").trim()));
                let key = self.win_profile(window);
                let file = notes_file(&hub::notes_dir(&key), &name);
                // The same meeting joined again: the note already there.
                if !file.exists() {
                    let text = meeting_text(
                        &title,
                        &line(&v["when"], 80),
                        &link,
                        &line(&v["place"], 120),
                        &people,
                    );
                    let made = file.parent().map(std::fs::create_dir_all);
                    if !matches!(made, Some(Ok(()))) || std::fs::write(&file, text).is_err() {
                        self.toast(engine, window, "The meeting note could not be saved");
                        return Some(true);
                    }
                    self.index_notes(&key);
                }
                let now = self.windows.get(&window).and_then(Model::active);
                self.run_notes(engine, window, "page_note", &json!({"name": name}), now);
                true
            }
            "day_page" => {
                self.open_page_tab(engine, window, "day.html");
                self.push_day(engine, window);
                false
            }
            "day_ready" => {
                self.push_state(engine, window);
                self.push_day(engine, window);
                let key = self.win_profile(window);
                self.cal_push(engine, &key);
                false
            }
            _ => return None,
        })
    }

    fn push_day(&mut self, engine: &WebEngine, window: WindowId) {
        let key = self.win_profile(window);
        let tasks = self.load_tasks(&key);
        // The page knows the local midnight; two days back is enough.
        let since = now_secs().saturating_sub(2 * 86_400);
        let done: Vec<Value> = tasks
            .iter()
            .flat_map(|t| {
                // A repeating task goes on after each time it was done.
                let mut at: Vec<u64> = t
                    .history
                    .iter()
                    .filter(|(at, what)| *at >= since && what.starts_with("Completed"))
                    .map(|(at, _)| *at)
                    .collect();
                if at.is_empty() && t.done && t.completed >= since {
                    at.push(t.completed);
                }
                at.into_iter()
                    .map(|at| json!({"text": t.text, "at": at}))
                    .collect::<Vec<_>>()
            })
            .collect();
        let open: Vec<Value> = tasks
            .iter()
            .filter(|t| !t.done && t.due > 0)
            .map(|t| json!({"text": t.text, "due": t.due}))
            .collect();
        let mut tabs = Vec::new();
        for (w, m) in &self.windows {
            if self.win_profile(*w) != key || !self.may_list(window, *w) {
                continue;
            }
            for s in &m.workspaces {
                for t in &s.tabs {
                    if engine.ui_tab_page(*t).is_none() {
                        let mut j = self.tab_json(engine, *t);
                        j["space"] = json!(s.name);
                        tabs.push(j);
                    }
                }
            }
        }
        let data = json!({
            "done": done, "due": open, "tabs": tabs, "time": self.time_report(&key),
        });
        engine.dock_execute(
            window,
            &format!("window.dsurf && dsurf.day && dsurf.day({data})"),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_meetings_note() {
        let t = meeting_text(
            "Plan",
            "Mon 10:00 – 10:30",
            "https://meet.test/x",
            "Room 4",
            &["A".into(), "B".into()],
        );
        assert!(t.starts_with("# Plan\n\nhttps://meet.test/x\n"));
        assert!(t.contains("**People:** A, B") && t.contains("**Where:** Room 4"));
        assert_eq!(line(&json!(" a \n b "), 10), "a b");
    }
}
