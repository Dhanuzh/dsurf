//! Notes: plain Markdown files in the notes folder (Documents/dsurf Notes),
//! so any editor can open them. Folders are subdirectories, tags come from
//! YAML front matter (`tags: [a, b]`) or inline `#tags`, favourites live in
//! the profile (`dsurf-notes.json`). Saving keeps the previous version in
//! `.history/` (at most one snapshot per 10 minutes, the last 20), and
//! deleting moves the file to `.trash/` instead of removing it.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use dsurf_engine::{Engine, TabId, WindowId};
use dsurf_engine_tauri::WebEngine;
use serde_json::{Value, json};

use super::hub::notes_dir;
use super::{Browser, now_secs};
use crate::prefs;

/// Folder levels below the notes folder.
const MAX_DEPTH: usize = 3;
const MAX_NOTES: usize = 2000;
const SNAPSHOT_EVERY: u64 = 600;
const SNAPSHOTS_KEPT: usize = 20;

/// One path segment from a title: letters, digits, spaces, dashes.
pub(super) fn safe_segment(s: &str) -> String {
    let t: String = s
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_') {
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

/// "Work/Ideas/Plan" → ("Work/Ideas", "Plan"), each segment made safe.
pub(super) fn split_name(name: &str) -> (String, String) {
    let mut parts: Vec<String> = name
        .split(['/', '\\'])
        .map(str::trim)
        .filter(|p| !p.is_empty() && *p != "." && *p != "..")
        .map(safe_segment)
        .collect();
    let title = parts.pop().unwrap_or_else(|| "Untitled".into());
    parts.truncate(MAX_DEPTH);
    (parts.join("/"), title)
}

/// A safe folder path ("" = top level).
pub(super) fn safe_folder(folder: &str) -> String {
    folder
        .split(['/', '\\'])
        .map(str::trim)
        .filter(|p| !p.is_empty() && *p != "." && *p != "..")
        .take(MAX_DEPTH)
        .map(safe_segment)
        .collect::<Vec<_>>()
        .join("/")
}

fn join(folder: &str, title: &str) -> String {
    if folder.is_empty() {
        title.to_owned()
    } else {
        format!("{folder}/{title}")
    }
}

/// The file of the note `rel`.
pub(super) fn notes_file(dir: &Path, rel: &str) -> PathBuf {
    file_of(dir, rel)
}

fn file_of(dir: &Path, rel: &str) -> PathBuf {
    let (folder, title) = split_name(rel);
    let mut p = dir.to_path_buf();
    for seg in folder.split('/').filter(|s| !s.is_empty()) {
        p.push(seg);
    }
    p.join(format!("{title}.md"))
}

/// Tags from front matter (`tags: [a, b]` or `tags: a, b`) and inline
/// `#tags` outside code; lower case, unique.
pub(super) fn parse_tags(text: &str) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    let mut push = |t: &str| {
        let t: String = t
            .trim()
            .trim_matches(|c| c == '"' || c == '\'')
            .trim_start_matches('#')
            .to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '/'))
            .take(40)
            .collect();
        if !t.is_empty() && !t.chars().all(|c| c.is_ascii_digit()) && !tags.contains(&t) {
            tags.push(t);
        }
    };
    let mut lines = text.lines().peekable();
    if lines.peek().is_some_and(|l| l.trim() == "---") {
        lines.next();
        for l in lines.by_ref() {
            if l.trim() == "---" {
                break;
            }
            if let Some(v) = l.trim().strip_prefix("tags:") {
                for t in v
                    .trim()
                    .trim_start_matches('[')
                    .trim_end_matches(']')
                    .split(',')
                {
                    push(t);
                }
            }
        }
    }
    let mut code = false;
    for l in lines {
        if l.trim_start().starts_with("```") {
            code = !code;
            continue;
        }
        if code {
            continue;
        }
        let mut prev = ' ';
        let chars: Vec<char> = l.chars().collect();
        for (i, c) in chars.iter().enumerate() {
            if *c == '#' && prev.is_whitespace() {
                let rest: String = chars[i + 1..]
                    .iter()
                    .take_while(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '/'))
                    .collect();
                // "# Heading" has a space after '#': not a tag.
                if !rest.is_empty() {
                    push(&rest);
                }
            }
            prev = *c;
        }
    }
    tags.truncate(30);
    tags
}

/// Text without front matter, for previews.
fn body(text: &str) -> &str {
    if let Some(rest) = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"))
        && let Some(end) = rest.find("\n---")
    {
        return rest[end + 4..].trim_start_matches(['\r', '\n']);
    }
    text
}

/// Subdirectories of the default profile's folder that belong to other
/// profiles (they keep their notes there).
fn profile_dirs(key: &str) -> HashSet<String> {
    if !key.is_empty() {
        return HashSet::new();
    }
    prefs::with(|p| p.profiles.iter().map(|x| safe_segment(&x.name)).collect())
}

/// Walk the notes folder: (notes, folders), as names relative to `dir`.
fn walk(dir: &Path, skip: &HashSet<String>) -> (Vec<(String, PathBuf)>, Vec<String>) {
    let mut notes = Vec::new();
    let mut folders = Vec::new();
    let mut stack = vec![(dir.to_path_buf(), String::new(), 0usize)];
    while let Some((path, rel, depth)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&path) else {
            continue;
        };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let p = e.path();
            if p.is_dir() {
                if depth >= MAX_DEPTH || (depth == 0 && skip.contains(&name)) {
                    continue;
                }
                let r = join(&rel, &name);
                folders.push(r.clone());
                stack.push((p, r, depth + 1));
            } else if p.extension().is_some_and(|x| x == "md")
                && let Some(stem) = p.file_stem()
            {
                notes.push((join(&rel, &stem.to_string_lossy()), p));
                if notes.len() >= MAX_NOTES {
                    return (notes, folders);
                }
            }
        }
    }
    folders.sort_by_key(|f| f.to_lowercase());
    (notes, folders)
}

/// Where a profile's notes are, to list them on another thread.
pub(super) struct NoteFiles {
    dir: PathBuf,
    skip: HashSet<String>,
}

pub(super) fn note_files(key: &str) -> NoteFiles {
    NoteFiles {
        dir: notes_dir(key),
        skip: profile_dirs(key),
    }
}

impl NoteFiles {
    /// (name, file) of each note.
    pub fn list(&self) -> Vec<(String, PathBuf)> {
        walk(&self.dir, &self.skip).0
    }
}

fn snapshot_dir(dir: &Path, rel: &str) -> PathBuf {
    dir.join(".history").join(rel.replace('/', "__"))
}

/// Keep the current text of `rel` as a snapshot before it is overwritten.
fn snapshot(dir: &Path, rel: &str, new_text: &str, force: bool) {
    let path = file_of(dir, rel);
    let Ok(old) = std::fs::read_to_string(&path) else {
        return;
    };
    if old == new_text || old.trim().is_empty() {
        return;
    }
    let sdir = snapshot_dir(dir, rel);
    let mut snaps = list_snapshots(&sdir);
    if !force
        && snaps
            .last()
            .is_some_and(|s| now_secs().saturating_sub(*s) < SNAPSHOT_EVERY)
    {
        return;
    }
    if std::fs::create_dir_all(&sdir).is_ok()
        && std::fs::write(sdir.join(format!("{}.md", now_secs())), old).is_ok()
    {
        snaps.push(now_secs());
    }
    while snaps.len() > SNAPSHOTS_KEPT {
        let s = snaps.remove(0);
        let _ = std::fs::remove_file(sdir.join(format!("{s}.md")));
    }
}

/// Snapshot times (Unix seconds), oldest first.
fn list_snapshots(sdir: &Path) -> Vec<u64> {
    let mut v: Vec<u64> = std::fs::read_dir(sdir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.path().file_stem()?.to_str()?.parse().ok())
        .collect();
    v.sort_unstable();
    v
}

/// A name for `title` in `folder` that no other note uses (`old` may be
/// replaced: it is the note being renamed).
fn free_name(dir: &Path, folder: &str, title: &str, old: &str) -> String {
    let mut n = 1;
    loop {
        let t = if n == 1 {
            title.to_owned()
        } else {
            format!("{title} {n}")
        };
        let rel = join(folder, &t);
        if rel == old || !file_of(dir, &rel).exists() {
            return rel;
        }
        n += 1;
    }
}

impl Browser {
    fn notes_meta_path(&self, key: &str) -> PathBuf {
        self.stores.dir(key).join("dsurf-notes.json")
    }

    fn note_favorites(&self, key: &str) -> Vec<String> {
        std::fs::read(self.notes_meta_path(key))
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .and_then(|v| serde_json::from_value(v["favorites"].clone()).ok())
            .unwrap_or_default()
    }

    fn set_note_favorites(&self, key: &str, favs: &[String]) {
        if self.stores.dir(key).as_os_str().is_empty() {
            return;
        }
        let p = self.notes_meta_path(key);
        crate::bgwrite::save(&p, json!({ "favorites": favs }).to_string().as_bytes());
    }

    /// Notes, newest first, with folder, tags, preview and favourite.
    pub(super) fn notes_list(&self, key: &str) -> Vec<Value> {
        let dir = notes_dir(key);
        let favs = self.note_favorites(key);
        let (notes, _) = walk(&dir, &profile_dirs(key));
        let mut list: Vec<(u64, Value)> = notes
            .into_iter()
            .map(|(rel, path)| {
                let modified = path
                    .metadata()
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_secs());
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                let preview: String = body(&text)
                    .lines()
                    .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
                    .take(2)
                    .collect::<Vec<_>>()
                    .join(" ")
                    .chars()
                    .take(140)
                    .collect();
                let (folder, title) = split_name(&rel);
                let tasks = text.matches("- [ ]").count();
                let words = body(&text).split_whitespace().count();
                (
                    modified,
                    json!({
                        "name": rel, "title": title, "folder": folder, "modified": modified,
                        "preview": preview, "tags": parse_tags(&text), "favorite": favs.contains(&rel),
                        "open_tasks": tasks, "words": words,
                    }),
                )
            })
            .collect();
        list.sort_by_key(|x| std::cmp::Reverse(x.0));
        list.into_iter().map(|(_, v)| v).collect()
    }

    pub(super) fn note_folders(&self, key: &str) -> Vec<String> {
        walk(&notes_dir(key), &profile_dirs(key)).1
    }

    fn notes_changed(&mut self, engine: &WebEngine, window: WindowId) {
        self.push_hub(engine, window);
        let key = self.win_profile(window);
        self.index_notes(&key);
    }

    /// A page's change to a note failed: say why, and tell the page.
    fn note_failed(&self, engine: &WebEngine, window: WindowId, v: &Value, e: &std::io::Error) {
        let why = crate::bgwrite::reason(e);
        self.toast(engine, window, &format!("Note not saved: {why}"));
        let data = json!({"why": why, "note": v});
        engine.dock_execute(
            window,
            &format!("window.dsurf && dsurf.noteFailed && dsurf.noteFailed({data})"),
        );
    }

    /// The note a page asked for: `name`, or with "" a new one about the
    /// page in front.
    pub(super) fn note_json(
        &self,
        engine: &WebEngine,
        window: WindowId,
        name: &str,
        tab: Option<TabId>,
        selection: &str,
    ) -> Value {
        if name.is_empty() {
            return page_note(engine, tab, selection);
        }
        let (f, t) = split_name(name);
        let rel = join(&f, &t);
        match std::fs::read_to_string(file_of(&notes_dir(&self.win_profile(window)), &rel)) {
            Ok(text) => json!({"name": rel, "folder": f, "title": t, "text": text}),
            Err(e) => {
                self.toast(
                    engine,
                    window,
                    &format!("Note not opened: {}", crate::bgwrite::reason(&e)),
                );
                Value::Null
            }
        }
    }

    /// Undo of "note_delete": out of the trash again. False when it could
    /// not (a new note has its name, or the file is gone).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn put_back_note(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        key: &str,
        name: &str,
        favorite: bool,
        from: &Path,
        to: &Path,
    ) -> bool {
        let back = !from.exists() && std::fs::rename(to, from).is_ok();
        if back && favorite {
            let mut favs = self.note_favorites(key);
            favs.push(name.to_owned());
            self.set_note_favorites(key, &favs);
        }
        self.notes_changed(engine, window);
        back
    }

    pub(super) fn run_notes(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        cmd: &str,
        v: &Value,
        tab: Option<TabId>,
    ) -> Option<bool> {
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
        let key = self.win_profile(window);
        let dir = notes_dir(&key);
        Some(match cmd {
            "open_notes" => {
                self.open_page_tab(engine, window, "notes.html");
                if !s("name").is_empty() {
                    self.note_pending = Some(s("name"));
                }
                false
            }
            "notes_ready" => {
                self.push_state(engine, window);
                self.push_hub(engine, window);
                if let Some(name) = self.note_pending.take() {
                    self.send_note(engine, window, &name);
                }
                false
            }
            "note_read" => {
                self.send_note(engine, window, &s("name"));
                false
            }
            "note_save" => {
                let text = s("text");
                let (mut folder, mut title) = split_name(&s("name"));
                if v.get("folder").is_some() {
                    folder = safe_folder(&s("folder"));
                }
                if s("name").trim().is_empty() || title == "Untitled" {
                    let first = body(&text)
                        .lines()
                        .find(|l| !l.trim().is_empty())
                        .unwrap_or("Untitled")
                        .trim_start_matches('#');
                    title = safe_segment(first);
                }
                let old = s("old");
                let old = if old.is_empty() {
                    String::new()
                } else {
                    let (f, t) = split_name(&old);
                    join(&f, &t)
                };
                let rel = free_name(&dir, &folder, &title, &old);
                let path = file_of(&dir, &rel);
                snapshot(
                    &dir,
                    if old.is_empty() { &rel } else { &old },
                    &text,
                    v.get("snapshot").and_then(Value::as_bool).unwrap_or(false),
                );
                // Whole or not at all: a full disk leaves the old text.
                if let Err(e) = crate::bgwrite::write_now(&path, text.as_bytes(), false) {
                    self.note_failed(engine, window, v, &e);
                    return Some(false);
                }
                if !old.is_empty() && old != rel {
                    let _ = std::fs::remove_file(file_of(&dir, &old));
                    let sold = snapshot_dir(&dir, &old);
                    if sold.exists() {
                        let _ = std::fs::rename(&sold, snapshot_dir(&dir, &rel));
                    }
                    let mut favs = self.note_favorites(&key);
                    if let Some(f) = favs.iter_mut().find(|f| **f == old) {
                        *f = rel.clone();
                        self.set_note_favorites(&key, &favs);
                    }
                }
                engine.dock_execute(
                    window,
                    &format!(
                        "window.dsurf && dsurf.noteSaved && dsurf.noteSaved({}, {})",
                        Value::String(rel),
                        v.get("key").unwrap_or(&Value::Null)
                    ),
                );
                self.notes_changed(engine, window);
                false
            }
            "note_delete" => {
                // Into .trash, never removed outright.
                let (f, t) = split_name(&s("name"));
                let rel = join(&f, &t);
                let from = file_of(&dir, &rel);
                let trash = dir.join(".trash");
                if from.exists() {
                    let to = trash.join(format!("{} {}.md", rel.replace('/', " - "), now_secs()));
                    let favorite = self.note_favorites(&key).contains(&rel);
                    if let Err(e) =
                        std::fs::create_dir_all(&trash).and_then(|()| std::fs::rename(&from, &to))
                    {
                        self.toast(
                            engine,
                            window,
                            &format!("Note not deleted: {}", crate::bgwrite::reason(&e)),
                        );
                        self.notes_changed(engine, window);
                        return Some(false);
                    }
                    let undo = super::undo::Undo::Note {
                        profile: key.clone(),
                        name: rel.clone(),
                        favorite,
                        from,
                        to,
                    };
                    self.toast_undo(engine, window, "Note moved to the trash", undo);
                }
                let mut favs = self.note_favorites(&key);
                favs.retain(|x| *x != rel);
                self.set_note_favorites(&key, &favs);
                self.notes_changed(engine, window);
                false
            }
            "note_move" => {
                let (f, t) = split_name(&s("name"));
                let old = join(&f, &t);
                let folder = safe_folder(&s("folder"));
                let rel = free_name(&dir, &folder, &t, &old);
                if rel != old {
                    let to = file_of(&dir, &rel);
                    if let Some(p) = to.parent() {
                        let _ = std::fs::create_dir_all(p);
                    }
                    if let Err(e) = std::fs::rename(file_of(&dir, &old), &to) {
                        self.toast(
                            engine,
                            window,
                            &format!("Note not moved: {}", crate::bgwrite::reason(&e)),
                        );
                    } else {
                        let sold = snapshot_dir(&dir, &old);
                        if sold.exists() {
                            let _ = std::fs::rename(&sold, snapshot_dir(&dir, &rel));
                        }
                        let mut favs = self.note_favorites(&key);
                        if let Some(x) = favs.iter_mut().find(|x| **x == old) {
                            *x = rel.clone();
                            self.set_note_favorites(&key, &favs);
                        }
                        engine.dock_execute(
                            window,
                            &format!(
                                "window.dsurf && dsurf.noteMoved && dsurf.noteMoved({}, {})",
                                Value::String(old),
                                Value::String(rel)
                            ),
                        );
                    }
                }
                self.notes_changed(engine, window);
                false
            }
            "note_favorite" => {
                let name = s("name");
                let on = v.get("on").and_then(Value::as_bool).unwrap_or(true);
                let mut favs = self.note_favorites(&key);
                favs.retain(|x| *x != name);
                if on {
                    favs.insert(0, name);
                }
                self.set_note_favorites(&key, &favs);
                self.notes_changed(engine, window);
                false
            }
            "note_folder_new" => {
                let f = safe_folder(&s("folder"));
                if !f.is_empty() {
                    let mut p = dir.clone();
                    for seg in f.split('/') {
                        p.push(seg);
                    }
                    if let Err(e) = std::fs::create_dir_all(p) {
                        self.toast(
                            engine,
                            window,
                            &format!("Folder not made: {}", crate::bgwrite::reason(&e)),
                        );
                    }
                }
                self.notes_changed(engine, window);
                false
            }
            "note_folder_rename" => {
                let (from, to) = (safe_folder(&s("from")), safe_folder(&s("to")));
                if !from.is_empty() && !to.is_empty() && from != to {
                    let path = |f: &str| f.split('/').fold(dir.clone(), |p, s| p.join(s));
                    if path(&to).exists() {
                        self.toast(engine, window, "A folder with that name exists");
                    } else {
                        if let Some(parent) = path(&to).parent() {
                            let _ = std::fs::create_dir_all(parent);
                        }
                        if let Err(e) = std::fs::rename(path(&from), path(&to)) {
                            self.toast(engine, window, &format!("Not renamed: {e}"));
                        } else {
                            let mut favs = self.note_favorites(&key);
                            for f in &mut favs {
                                if let Some(rest) = f.strip_prefix(&format!("{from}/")) {
                                    *f = format!("{to}/{rest}");
                                }
                            }
                            self.set_note_favorites(&key, &favs);
                        }
                    }
                }
                self.notes_changed(engine, window);
                false
            }
            "note_folder_delete" => {
                // Only an empty folder: notes are never deleted with it.
                let f = safe_folder(&s("folder"));
                let p = f.split('/').fold(dir.clone(), |p, s| p.join(s));
                if !f.is_empty() && std::fs::remove_dir(&p).is_err() {
                    self.toast(engine, window, "Only empty folders can be deleted");
                }
                self.notes_changed(engine, window);
                false
            }
            "note_history" => {
                let (f, t) = split_name(&s("name"));
                let rel = join(&f, &t);
                let sdir = snapshot_dir(&dir, &rel);
                let list: Vec<Value> = list_snapshots(&sdir)
                    .into_iter()
                    .rev()
                    .map(|at| {
                        let text = std::fs::read_to_string(sdir.join(format!("{at}.md")))
                            .unwrap_or_default();
                        json!({"at": at, "words": body(&text).split_whitespace().count()})
                    })
                    .collect();
                let data = json!({"name": rel, "list": list});
                engine.dock_execute(
                    window,
                    &format!("window.dsurf && dsurf.noteHistory && dsurf.noteHistory({data})"),
                );
                false
            }
            "note_history_read" => {
                let (f, t) = split_name(&s("name"));
                let rel = join(&f, &t);
                let at = v.get("at").and_then(Value::as_u64).unwrap_or(0);
                let text =
                    std::fs::read_to_string(snapshot_dir(&dir, &rel).join(format!("{at}.md")))
                        .unwrap_or_default();
                let data = json!({"name": rel, "at": at, "text": text});
                engine.dock_execute(
                    window,
                    &format!("window.dsurf && dsurf.noteVersion && dsurf.noteVersion({data})"),
                );
                false
            }
            "notes_folder" => {
                let _ = std::fs::create_dir_all(&dir);
                super::open_folder(&dir);
                false
            }
            "note_from_page" => {
                // A new note quoting the page in front (and its selection).
                let data = page_note(engine, tab, &s("selection"));
                engine.dock_execute(
                    window,
                    &format!("window.dsurf && dsurf.note && dsurf.note({data})"),
                );
                false
            }
            // The Notes panel beside the page, at one of its notes or (no
            // name) at a new one about it.
            "page_note" => {
                let data = self.note_json(engine, window, &s("name"), tab, &s("selection"));
                if data.is_null() {
                    self.index_notes(&key);
                    return Some(false);
                }
                self.hub_pane = "notes".into();
                self.hub_note = data;
                if engine.dock_page(window).as_deref() != Some("hub.html") {
                    engine.dock_show(window, "hub.html", super::hub::HUB_WIDTH);
                    engine.dock_focus_soon(window);
                } else {
                    engine.dock_focus(window);
                }
                self.push_hub(engine, window);
                self.dirty.insert(window);
                false
            }
            _ => return None,
        })
    }

    fn send_note(&self, engine: &WebEngine, window: WindowId, name: &str) {
        let data = self.note_json(engine, window, name, None, "");
        if !data.is_null() {
            engine.dock_execute(
                window,
                &format!("window.dsurf && dsurf.note && dsurf.note({data})"),
            );
        }
    }
}

/// A new note about the page in `tab`: its title, link and what was
/// selected on it. The link is what brings the note up on that page again.
fn page_note(engine: &WebEngine, tab: Option<TabId>, selection: &str) -> Value {
    let (title, url) = tab
        .and_then(|t| engine.tab_state(t).ok())
        .map(|st| (st.current().title.clone(), st.current().url.clone()))
        .unwrap_or_default();
    let quote = if selection.trim().is_empty() {
        String::new()
    } else {
        format!(
            "\n{}\n",
            selection
                .trim()
                .lines()
                .map(|l| format!("> {l}"))
                .collect::<Vec<_>>()
                .join("\n")
        )
    };
    let heading = if title.is_empty() { "Note" } else { &title };
    let label = if title.is_empty() { &url } else { &title };
    json!({"name": "", "text": format!("# {heading}\n\n[{label}]({url})\n{quote}\n")})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_folders() {
        assert_eq!(
            split_name("Work/Ideas/Plan: Q4?"),
            ("Work/Ideas".into(), "Plan Q4".into())
        );
        assert_eq!(
            split_name("../../etc/passwd"),
            ("etc".into(), "passwd".into())
        );
        assert_eq!(split_name("a/b/c/d/e"), ("a/b/c".into(), "e".into()));
        assert_eq!(safe_folder(" Work / ../x "), "Work/x");
        assert_eq!(split_name(""), (String::new(), "Untitled".into()));
    }

    #[test]
    fn tags_from_front_matter_and_text() {
        let t = "---\ntags: [Rust, \"web dev\"]\n---\n# Heading\nSee #browser and #rust, not a#b.\n```\n#notatag\n```\nIssue #42";
        assert_eq!(parse_tags(t), ["rust", "webdev", "browser"]);
        assert_eq!(body("---\ntags: a\n---\nHello"), "Hello");
        assert_eq!(body("No front matter"), "No front matter");
    }

    #[test]
    fn snapshots_and_free_names() {
        let dir = std::env::temp_dir().join(format!("dsurf-notes-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Work")).expect("dir");
        std::fs::write(file_of(&dir, "Work/Plan"), "v1").expect("write");
        snapshot(&dir, "Work/Plan", "v2", false);
        assert_eq!(list_snapshots(&snapshot_dir(&dir, "Work/Plan")).len(), 1);
        // Within 10 minutes no second snapshot.
        snapshot(&dir, "Work/Plan", "v3", false);
        assert_eq!(list_snapshots(&snapshot_dir(&dir, "Work/Plan")).len(), 1);
        assert_eq!(free_name(&dir, "Work", "Plan", ""), "Work/Plan 2");
        assert_eq!(free_name(&dir, "Work", "Plan", "Work/Plan"), "Work/Plan");
        let (notes, folders) = walk(&dir, &HashSet::new());
        assert_eq!(notes.len(), 1);
        assert_eq!(folders, ["Work"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
