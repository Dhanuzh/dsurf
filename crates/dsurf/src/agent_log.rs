//! What agents did: every page action by dsurf's own agent and by
//! connected tools (MCP clients such as dcode-ai), with the site and the
//! outcome. Shown in Settings › AI Agent; kept across restarts in
//! `Session/agent-log.jsonl` (last 300 entries).

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

const KEEP: usize = 300;

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Entry {
    /// Unix seconds.
    pub at: u64,
    /// "dsurf agent" or the connected tool's name.
    pub who: String,
    pub site: String,
    pub what: String,
    /// "done", "declined", "blocked" or an error.
    pub result: String,
}

static LOG: Mutex<VecDeque<Entry>> = Mutex::new(VecDeque::new());
static PATH: OnceLock<PathBuf> = OnceLock::new();

/// Load the saved log and write to `path` from now on.
pub fn init(path: PathBuf) {
    if let Ok(text) = std::fs::read_to_string(&path)
        && let Ok(mut log) = LOG.lock()
    {
        log.clear();
        for e in text
            .lines()
            .filter_map(|l| serde_json::from_str::<Entry>(l).ok())
        {
            log.push_back(e);
        }
        while log.len() > KEEP {
            log.pop_front();
        }
    }
    let _ = PATH.set(path);
}

pub fn site_of(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|u| {
            u.host_str()
                .map(|h| h.trim_start_matches("www.").to_owned())
        })
        .unwrap_or_default()
}

pub fn record(who: &str, site: &str, what: &str, result: &str) {
    let e = Entry {
        at: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs()),
        who: who.chars().take(60).collect(),
        site: site.chars().take(120).collect(),
        what: what.chars().take(200).collect(),
        result: result.chars().take(200).collect(),
    };
    let Ok(mut log) = LOG.lock() else { return };
    log.push_back(e);
    let trimmed = log.len() > KEEP;
    while log.len() > KEEP {
        log.pop_front();
    }
    if let Some(path) = PATH.get() {
        if let Some(d) = path.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        // Rewrite when trimming, else append one line.
        if trimmed {
            let text: String = log
                .iter()
                .filter_map(|e| serde_json::to_string(e).ok())
                .map(|l| l + "\n")
                .collect();
            let _ = std::fs::write(path, text);
        } else if let (Ok(line), Ok(mut f)) = (
            serde_json::to_string(log.back().expect("just pushed")),
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path),
        ) {
            use std::io::Write;
            let _ = writeln!(f, "{line}");
        }
    }
}

/// Newest first.
pub fn recent(n: usize) -> Vec<Entry> {
    LOG.lock()
        .map(|l| l.iter().rev().take(n).cloned().collect())
        .unwrap_or_default()
}

pub fn clear() {
    if let Ok(mut l) = LOG.lock() {
        l.clear();
    }
    if let Some(p) = PATH.get() {
        let _ = std::fs::remove_file(p);
    }
}

/// Short, private description of an action (typed text is not kept).
pub fn describe(action: &dsurf_agent::actions::Action, element: &str) -> String {
    use dsurf_agent::actions::Action;
    // Role and name only (no current values).
    let element = element.split("[ref=").next().unwrap_or("").trim();
    let element = element.split(" value=").next().unwrap_or("").trim();
    let el = if element.is_empty() {
        String::new()
    } else {
        format!(" {element}")
    };
    match action {
        Action::Click { .. } => format!("click{el}"),
        Action::Type { text, submit, .. } => format!(
            "type {} characters into{el}{}",
            text.chars().count(),
            if *submit { " and submit" } else { "" }
        ),
        Action::Press { key } => format!("press {key}"),
        Action::ScrollTo { .. } => format!("scroll to{el}"),
    }
}
