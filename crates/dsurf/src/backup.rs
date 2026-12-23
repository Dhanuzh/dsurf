//! Settings › Import Data › Back up: one JSON file with dsurf's settings,
//! bookmarks, sessions, notes, tasks, spaces and history, and putting it
//! back. Passwords stay out (they have their own export); so do the agent
//! key and the shields caches. The same file, always encrypted, is written
//! once a week to a folder the user picks ([`auto`]).
//!
//! The notes are Markdown files in a folder of their own (outside the
//! profile); a backup holds them as `notes/<path>.md`. A restore never
//! drops a note: a newer text it replaces goes to that note's history.
//!
//! A restore is staged in `restore-pending/` and moved into place when
//! dsurf next starts, before anything is loaded: the running browser
//! would write its own copies over files changed under it.

use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Folder a restore waits in until the next start.
const PENDING: &str = "restore-pending";

/// Files of the dsurf folder itself.
const ROOT_FILES: &[&str] = &[
    "prefs.json",
    "Session/session.json",
    "Session/routes.json",
    "Session/schedules.json",
];

/// Calendar links are secret addresses: only an encrypted backup has them.
const CALENDARS: &str = "dsurf-calendars/calendars.json";

/// Where a backup keeps the notes folder.
const NOTES: &str = "notes/";

/// Notes in a backup at most, and the longest one.
const MAX_NOTES: usize = 5_000;
const MAX_NOTE_BYTES: u64 = 5_000_000;

/// Weekly backups kept in the folder.
const KEEP: usize = 5;

/// Files of each profile folder.
const PROFILE_FILES: &[&str] = &[
    "dsurf-bookmarks.json",
    "dsurf-notes.json",
    "dsurf-tasks.json",
    "dsurf-task-lists.json",
    "dsurf-tab-sets.json",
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
    match rel.split_once('/') {
        Some((dir, file)) => {
            (dir == "Default"
                || dir.strip_prefix("Profile-").is_some_and(|id| {
                    !id.is_empty()
                        && id
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                }))
                && (PROFILE_FILES.contains(&file) || file == CALENDARS)
        }
        _ => false,
    }
}

/// Whether `rel` is a note a backup may hold: a Markdown file inside the
/// notes folder, not one of its hidden folders.
fn allowed_note(rel: &str) -> bool {
    let Some(path) = rel.strip_prefix(NOTES) else {
        return false;
    };
    let parts: Vec<&str> = path.split('/').collect();
    parts.len() <= 6
        && path.ends_with(".md")
        && parts.iter().all(|p| {
            !p.is_empty()
                && !p.starts_with('.')
                && !p.ends_with([' ', '.'])
                && !p.chars().any(|c| {
                    c.is_control() || matches!(c, '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
                })
        })
}

/// The notes under `dir`: (name in the backup, file).
fn notes_of(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    let mut stack = vec![(dir.to_path_buf(), String::new(), 0)];
    while let Some((path, rel, depth)) = stack.pop() {
        for e in std::fs::read_dir(&path).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let rel = format!("{rel}{name}");
            let Ok(kind) = e.file_type() else { continue };
            if kind.is_dir() && !name.starts_with('.') && depth < 5 {
                stack.push((e.path(), format!("{rel}/"), depth + 1));
            } else if kind.is_file() && allowed_note(&format!("{NOTES}{rel}")) {
                out.push((format!("{NOTES}{rel}"), e.path()));
            }
        }
    }
    out.sort();
    out
}

/// Every file a backup of `root` holds, relative to it.
fn files_of(root: &Path) -> Vec<String> {
    let mut out: Vec<String> = ROOT_FILES.iter().map(|s| (*s).to_owned()).collect();
    if let Ok(dirs) = std::fs::read_dir(root) {
        for d in dirs.flatten() {
            let name = d.file_name().to_string_lossy().into_owned();
            if d.path().is_dir() {
                for f in PROFILE_FILES.iter().chain([&CALENDARS]) {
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

/// The backup of `root` and the `notes` folder as JSON text, and how many
/// files it holds. `secret`: it will be encrypted.
///
/// # Errors
/// A note that cannot go in: better no backup than one that looks whole.
fn make(root: &Path, notes: &Path, secret: bool) -> std::io::Result<(String, usize)> {
    let mut files = Map::new();
    let list = notes_of(notes);
    if list.len() > MAX_NOTES {
        return Err(std::io::Error::other(format!(
            "more than {MAX_NOTES} notes do not fit in a backup"
        )));
    }
    for (rel, path) in list {
        let bad = |why: String| std::io::Error::other(format!("the note {rel}: {why}"));
        if path.metadata().map_err(|e| bad(e.to_string()))?.len() > MAX_NOTE_BYTES {
            return Err(bad("it is too long".into()));
        }
        let bytes = std::fs::read(&path).map_err(|e| bad(e.to_string()))?;
        let text = String::from_utf8_lossy(&bytes).into_owned();
        files.insert(rel, Value::String(text));
    }
    for rel in files_of(root) {
        if rel.ends_with(CALENDARS) && !secret {
            continue;
        }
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
    Ok((doc.to_string(), n))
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

/// Today as in a backup's file name.
fn stamp() -> String {
    let day = i64::try_from(crate::browser::now_secs() / 86_400).unwrap_or(0);
    crate::browser::backup_day(day)
}

/// Write the weekly backup into `dir`, encrypted with `password`, and drop
/// the oldest ones this dsurf profile wrote there; how many files it holds.
/// Other files in the folder, another computer's backups too, stay.
pub fn auto(root: &Path, notes: &Path, dir: &Path, password: &str) -> std::io::Result<usize> {
    if password.is_empty() {
        return Err(std::io::Error::other("its password is missing"));
    }
    let (text, n) = make(root, notes, true)?;
    let text = lock(&text, password).map_err(std::io::Error::other)?;
    let tag = tag_of(root);
    let path = dir.join(format!("dsurf-weekly-{tag}-{}.json", stamp()));
    // Written beside the last good one, and read back as a restore would,
    // before it counts (and before an old one goes).
    let fresh = path.with_extension("new");
    let checked = crate::bgwrite::write_now(&fresh, text.as_bytes(), false).and_then(|()| {
        let back = std::fs::read_to_string(&fresh)?;
        check(&back, password, n).map_err(std::io::Error::other)
    });
    if let Err(e) = checked {
        let _ = std::fs::remove_file(&fresh);
        return Err(e);
    }
    std::fs::rename(&fresh, &path)?;
    let mut mine: Vec<PathBuf> = std::fs::read_dir(dir)?
        .flatten()
        .filter(|e| is_weekly(&e.file_name().to_string_lossy(), &tag))
        .map(|e| e.path())
        .collect();
    // The date is in the name: by name is by age.
    mine.sort();
    for old in mine.iter().rev().skip(KEEP) {
        let _ = std::fs::remove_file(old);
    }
    Ok(n)
}

/// Open the backup `text` as a restore would: all `n` files must be in it.
fn check(text: &str, password: &str, n: usize) -> Result<(), String> {
    let found = files_in(text, password)
        .map_err(|e| format!("the file cannot be read back ({e})"))?
        .len();
    if found == n {
        Ok(())
    } else {
        Err(format!(
            "the file holds {found} of {n} things when read back"
        ))
    }
}

/// `dsurf-weekly-<tag>-YYYY-MM-DD.json`, and nothing else.
fn is_weekly(name: &str, tag: &str) -> bool {
    name.strip_prefix("dsurf-weekly-")
        .and_then(|r| r.strip_prefix(tag))
        .and_then(|r| r.strip_prefix('-'))
        .and_then(|r| r.strip_suffix(".json"))
        .is_some_and(|d| {
            d.len() == 10
                && d.chars().enumerate().all(|(i, c)| match i {
                    4 | 7 => c == '-',
                    _ => c.is_ascii_digit(),
                })
        })
}

/// A short name for this profile on this computer (FNV-1a).
fn tag_of(root: &Path) -> String {
    let pc = std::env::var("COMPUTERNAME").unwrap_or_default();
    let h = format!("{pc}|{}", root.display())
        .bytes()
        .fold(0x811c_9dc5_u32, |h, b| {
            (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
        });
    format!("{h:08x}")
}

/// Write the backup of `root` and `notes` into `dir`, encrypted when
/// `password` is not empty; the file's path and its count.
pub fn export(
    root: &Path,
    notes: &Path,
    dir: &Path,
    password: &str,
) -> std::io::Result<(PathBuf, usize)> {
    let (mut text, n) = make(root, notes, !password.is_empty())?;
    if !password.is_empty() {
        text = lock(&text, password).map_err(std::io::Error::other)?;
    }
    let stamp = stamp();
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
    let files = files_in(text, password)?;
    let pending = root.join(PENDING);
    let _ = std::fs::remove_dir_all(&pending);
    let n = files.len();
    for (rel, body) in files {
        let path = pending.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(&path, body).map_err(|e| e.to_string())?;
    }
    if n == 0 {
        let _ = std::fs::remove_dir_all(&pending);
        return Err("The backup holds nothing dsurf can restore".into());
    }
    Ok(n)
}

/// What a restore of the backup `text` would put back: (path, content).
fn files_in(text: &str, password: &str) -> Result<Vec<(String, String)>, String> {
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
    Ok(files
        .iter()
        .filter_map(|(rel, body)| {
            let body = body.as_str()?;
            let json = allowed(rel) && serde_json::from_str::<Value>(body).is_ok();
            (json || allowed_note(rel)).then(|| (rel.clone(), body.to_owned()))
        })
        .collect())
}

/// What the restore at this start did: files put back, and those that
/// could not be (told to the user once there is a window).
pub static RESTORED: Mutex<Option<(usize, usize)>> = Mutex::new(None);

/// Start: move a staged restore into place (before settings load); the
/// notes go to the `notes` folder.
pub fn apply_pending(root: &Path, notes: &Path) {
    let pending = root.join(PENDING);
    if !pending.is_dir() {
        return;
    }
    let (mut n, mut failed) = (0, 0);
    let put = |rel: &str, to: PathBuf| -> bool {
        let from = pending.join(rel);
        let done = to
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::copy(&from, &to));
        if let Err(e) = &done {
            crate::log(&format!("dsurf: {rel} not restored: {e}"));
        }
        done.is_ok()
    };
    for rel in files_of(&pending) {
        if put(&rel, root.join(&rel)) {
            n += 1;
        } else {
            failed += 1;
        }
    }
    for (rel, from) in notes_of(&pending.join(NOTES)) {
        let name = rel.trim_start_matches(NOTES);
        let to = notes.join(name);
        // The text it replaces stays in the note's version history.
        if let Ok(now) = std::fs::read(&to)
            && std::fs::read(&from).is_ok_and(|b| b != now)
        {
            let old = notes
                .join(".history")
                .join(name.trim_end_matches(".md").replace('/', "__"))
                .join(format!("{}.md", crate::browser::now_secs()));
            if let Err(e) = crate::bgwrite::write_now(&old, &now, false) {
                failed += 1;
                crate::log(&format!("dsurf: {rel} left as it is: {e}"));
                continue;
            }
        }
        if put(&rel, to) {
            n += 1;
        } else {
            failed += 1;
        }
    }
    let _ = std::fs::remove_dir_all(&pending);
    crate::log(&format!(
        "dsurf: restored {n} files from a backup, {failed} failed"
    ));
    *RESTORED.lock().unwrap_or_else(|e| e.into_inner()) = Some((n, failed));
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
    fn notes_stay_in_their_folder() {
        assert!(allowed_note("notes/Plan.md"));
        assert!(allowed_note("notes/Work/Q4/Plan é.md"));
        for bad in [
            "notes/../x.md",
            "notes/.trash/x.md",
            "notes/C:/x.md",
            "notes/a\\..\\x.md",
            "notes//x.md",
            "notes/x.exe",
            "notes/x.md/",
            "prefs.md",
        ] {
            assert!(!allowed_note(bad), "{bad}");
        }
    }

    #[test]
    fn weekly_backup_keeps_the_last_few_of_its_own() {
        let base = std::env::temp_dir().join(format!("dsurf-weekly-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (root, dir) = (base.join("root"), base.join("out"));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(root.join("prefs.json"), "{}").unwrap();
        let tag = tag_of(&root);
        for d in 1..=7 {
            std::fs::write(
                dir.join(format!("dsurf-weekly-{tag}-2020-01-0{d}.json")),
                "",
            )
            .unwrap();
        }
        let others = [
            "dsurf-weekly-00000000-2020-01-01.json".to_owned(),
            format!("dsurf-weekly-{tag}-2020-01-01 (copy).json"),
            "dsurf-backup-2020-01-01.json".to_owned(),
        ];
        for o in &others {
            std::fs::write(dir.join(o), "").unwrap();
        }
        assert!(auto(&root, &base.join("none"), &dir, "").is_err());
        assert_eq!(
            auto(&root, &base.join("none"), &dir, "long password").unwrap(),
            1
        );
        let left: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(others.iter().all(|o| left.contains(o)));
        assert_eq!(left.iter().filter(|n| is_weekly(n, &tag)).count(), KEEP);
        assert!(left.contains(&format!("dsurf-weekly-{tag}-2020-01-07.json")));
        assert!(!left.contains(&format!("dsurf-weekly-{tag}-2020-01-03.json")));
        let _ = std::fs::remove_dir_all(&base);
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
        let (na, nb) = (base.join("na"), base.join("nb"));
        std::fs::create_dir_all(na.join("Work/.x")).unwrap();
        std::fs::create_dir_all(na.join(".trash")).unwrap();
        std::fs::create_dir_all(&nb).unwrap();
        std::fs::write(na.join("Work/Plan.md"), "# Plan").unwrap();
        std::fs::write(na.join(".trash/Gone.md"), "gone").unwrap();
        std::fs::write(na.join("Same.md"), "same").unwrap();
        std::fs::write(nb.join("Same.md"), "newer text").unwrap();
        std::fs::write(nb.join("Mine.md"), "not in the backup").unwrap();
        std::fs::create_dir_all(a.join("Default/dsurf-calendars")).unwrap();
        std::fs::write(a.join("Default").join(CALENDARS), r#"[{"url":"key"}]"#).unwrap();
        let (text, n) = make(&a, &na, false).unwrap();
        assert_eq!(n, 4);
        assert!(!text.contains("secret") && !text.contains("gone") && !text.contains("key"));
        assert_eq!(make(&a, &na, true).unwrap().1, 5);
        // Locked: unreadable, and opens only with its password.
        let locked = lock(&text, "correct horse").unwrap();
        assert!(!locked.contains("bookmarks") && !locked.contains("theme"));
        assert!(stage(&b, &locked, "").unwrap_err().contains("password"));
        assert!(stage(&b, &locked, "wrong").unwrap_err().contains("Wrong"));
        assert!(!b.join(PENDING).exists());
        assert_eq!(stage(&b, &locked, "correct horse").unwrap(), 4);
        assert_eq!(stage(&b, &text, "").unwrap(), 4);
        assert!(
            !b.join("prefs.json").exists(),
            "nothing changes before the restart"
        );
        apply_pending(&b, &nb);
        let note = |p: &str| std::fs::read_to_string(nb.join(p)).unwrap();
        assert_eq!(note("Work/Plan.md"), "# Plan");
        assert_eq!(note("Same.md"), "same");
        assert_eq!(note("Mine.md"), "not in the backup");
        let kept = std::fs::read_dir(nb.join(".history/Same"))
            .unwrap()
            .flatten()
            .next()
            .unwrap();
        assert_eq!(std::fs::read_to_string(kept.path()).unwrap(), "newer text");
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
