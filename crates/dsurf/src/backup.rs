//! Settings › General › Back up: one JSON file with dsurf's settings,
//! bookmarks, sessions, notes, tasks, spaces and history, and putting it
//! back. Passwords stay out (they have their own export); so do the agent
//! key and the shields caches.
//!
//! A restore is staged in `restore-pending/` and moved into place when
//! dsurf next starts, before anything is loaded: the running browser
//! would write its own copies over files changed under it.

use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

/// Folder a restore waits in until the next start.
const PENDING: &str = "restore-pending";

/// Files of the dsurf folder itself.
const ROOT_FILES: &[&str] = &["prefs.json", "Session/session.json"];

/// Files of each profile folder.
const PROFILE_FILES: &[&str] = &[
    "dsurf-bookmarks.json",
    "dsurf-notes.json",
    "dsurf-tasks.json",
    "dsurf-works.json",
    "dsurf-chats.json",
    "dsurf-history.json",
    "dsurf-time.json",
];

/// Whether `rel` (forward slashes) is a file a backup may hold.
fn allowed(rel: &str) -> bool {
    if ROOT_FILES.contains(&rel) {
        return true;
    }
    let mut parts = rel.split('/');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(dir), Some(file), None) => {
            (dir == "Default"
                || dir.strip_prefix("Profile-").is_some_and(|id| {
                    !id.is_empty()
                        && id
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                }))
                && PROFILE_FILES.contains(&file)
        }
        _ => false,
    }
}

/// Every file a backup of `root` holds, relative to it.
fn files_of(root: &Path) -> Vec<String> {
    let mut out: Vec<String> = ROOT_FILES.iter().map(|s| (*s).to_owned()).collect();
    if let Ok(dirs) = std::fs::read_dir(root) {
        for d in dirs.flatten() {
            let name = d.file_name().to_string_lossy().into_owned();
            if d.path().is_dir() {
                for f in PROFILE_FILES {
                    let rel = format!("{name}/{f}");
                    if allowed(&rel) {
                        out.push(rel);
                    }
                }
            }
        }
    }
    out.retain(|r| root.join(r).is_file());
    out.sort();
    out
}

/// The backup of `root` as JSON text, and how many files it holds.
pub fn make(root: &Path) -> (String, usize) {
    let mut files = Map::new();
    for rel in files_of(root) {
        if let Ok(text) = std::fs::read_to_string(root.join(&rel))
            && serde_json::from_str::<Value>(&text).is_ok()
        {
            files.insert(rel, Value::String(text));
        }
    }
    let n = files.len();
    let doc = json!({
        "dsurf_backup": 1,
        "app": env!("CARGO_PKG_VERSION"),
        "made": crate::browser::now_secs(),
        "files": files,
    });
    (doc.to_string(), n)
}

/// A backup locked with `password`: only this wrapper can be read without it.
fn lock(text: &str, password: &str) -> Result<String, String> {
    Ok(json!({
        "dsurf_backup": 2,
        "app": env!("CARGO_PKG_VERSION"),
        "made": crate::browser::now_secs(),
        "sealed": crate::browser::seal_text(password, text)?,
    })
    .to_string())
}

/// Write the backup of `root` into `dir`, encrypted when `password` is not
/// empty; the file's path and its count.
pub fn export(root: &Path, dir: &Path, password: &str) -> std::io::Result<(PathBuf, usize)> {
    let (mut text, n) = make(root);
    if !password.is_empty() {
        text = lock(&text, password).map_err(std::io::Error::other)?;
    }
    let day = i64::try_from(crate::browser::now_secs() / 86_400).unwrap_or(0);
    let stamp = crate::browser::backup_day(day);
    std::fs::create_dir_all(dir)?;
    let mut path = dir.join(format!("dsurf-backup-{stamp}.json"));
    let mut i = 2;
    while path.exists() {
        path = dir.join(format!("dsurf-backup-{stamp}-{i}.json"));
        i += 1;
    }
    std::fs::write(&path, text)?;
    Ok((path, n))
}

/// Check a backup and stage it under `root` for the next start; how many
/// files it will put back.
///
/// `password` opens an encrypted one.
pub fn stage(root: &Path, text: &str, password: &str) -> Result<usize, String> {
    let read = |t: &str| -> Result<Value, String> {
        serde_json::from_str(t).map_err(|_| "This is not a dsurf backup file".to_owned())
    };
    let mut doc = read(text)?;
    if doc["dsurf_backup"].as_u64() == Some(2) {
        if password.is_empty() {
            return Err("This backup needs its password".into());
        }
        let open = crate::browser::open_text(password, &doc["sealed"])
            .ok_or("Wrong password, or the backup file is damaged")?;
        doc = read(&open)?;
    }
    if doc["dsurf_backup"].as_u64() != Some(1) {
        return Err("This is not a dsurf backup file".into());
    }
    let files = doc["files"]
        .as_object()
        .ok_or("The backup holds no files")?;
    let pending = root.join(PENDING);
    let _ = std::fs::remove_dir_all(&pending);
    let mut n = 0;
    for (rel, body) in files {
        let Some(body) = body.as_str() else { continue };
        if !allowed(rel) || serde_json::from_str::<Value>(body).is_err() {
            continue;
        }
        let path = pending.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(&path, body).map_err(|e| e.to_string())?;
        n += 1;
    }
    if n == 0 {
        let _ = std::fs::remove_dir_all(&pending);
        return Err("The backup holds nothing dsurf can restore".into());
    }
    Ok(n)
}

/// Start: move a staged restore into place (before settings load).
pub fn apply_pending(root: &Path) {
    let pending = root.join(PENDING);
    if !pending.is_dir() {
        return;
    }
    let mut n = 0;
    for rel in ROOT_FILES.iter().map(|s| (*s).to_owned()).chain(
        std::fs::read_dir(&pending)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|d| d.path().is_dir())
            .flat_map(|d| {
                let name = d.file_name().to_string_lossy().into_owned();
                PROFILE_FILES.iter().map(move |f| format!("{name}/{f}"))
            }),
    ) {
        let from = pending.join(&rel);
        if !allowed(&rel) || !from.is_file() {
            continue;
        }
        let to = root.join(&rel);
        if let Some(parent) = to.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if std::fs::copy(&from, &to).is_ok() {
            n += 1;
        }
    }
    let _ = std::fs::remove_dir_all(&pending);
    crate::log(&format!("dsurf: restored {n} files from a backup"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_files_go_in_or_out() {
        assert!(allowed("prefs.json"));
        assert!(allowed("Default/dsurf-bookmarks.json"));
        assert!(allowed("Profile-work_1/dsurf-notes.json"));
        assert!(!allowed("vault.json"));
        assert!(!allowed("agent.json"));
        assert!(!allowed("../prefs.json"));
        assert!(!allowed("Default/../../x.json"));
        assert!(!allowed("Profile-/dsurf-notes.json"));
        assert!(!allowed("Default/EBWebView/Cookies"));
        assert!(!allowed("C:/Windows/x.json"));
    }

    #[test]
    fn backup_round_trip() {
        let base = std::env::temp_dir().join(format!("dsurf-backup-test-{}", std::process::id()));
        let a = base.join("a");
        let b = base.join("b");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(a.join("Default")).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        std::fs::write(a.join("prefs.json"), r#"{"theme":"dark"}"#).unwrap();
        std::fs::write(a.join("vault.json"), r#"{"secret":1}"#).unwrap();
        std::fs::write(a.join("Default/dsurf-bookmarks.json"), "[1,2]").unwrap();
        let (text, n) = make(&a);
        assert_eq!(n, 2);
        assert!(!text.contains("secret"));
        // Locked: unreadable, and opens only with its password.
        let locked = lock(&text, "correct horse").unwrap();
        assert!(!locked.contains("bookmarks") && !locked.contains("theme"));
        assert!(stage(&b, &locked, "").unwrap_err().contains("password"));
        assert!(stage(&b, &locked, "wrong").unwrap_err().contains("Wrong"));
        assert!(!b.join(PENDING).exists());
        assert_eq!(stage(&b, &locked, "correct horse").unwrap(), 2);
        assert_eq!(stage(&b, &text, "").unwrap(), 2);
        assert!(
            !b.join("prefs.json").exists(),
            "nothing changes before the restart"
        );
        apply_pending(&b);
        assert_eq!(
            std::fs::read_to_string(b.join("prefs.json")).unwrap(),
            r#"{"theme":"dark"}"#
        );
        assert_eq!(
            std::fs::read_to_string(b.join("Default/dsurf-bookmarks.json")).unwrap(),
            "[1,2]"
        );
        assert!(!b.join(PENDING).exists());
        assert!(stage(&b, "{}", "").is_err());
        assert!(stage(&b, r#"{"dsurf_backup":1,"files":{"vault.json":"{}"}}"#, "").is_err());
        let _ = std::fs::remove_dir_all(&base);
    }
}
