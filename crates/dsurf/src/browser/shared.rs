//! Shared folders: a sidebar folder whose links live in a small JSON file
//! in a cloud-drive folder (OneDrive, Google Drive, Dropbox, iCloud). Share
//! that file or its folder through the drive; everyone who adds it in
//! dsurf sees the same links. dsurf only reads and writes the file: the
//! drive app does the syncing. Shown like a live folder (its `feed` is the
//! file's `file:` URL), re-read every 30 seconds.

use std::path::{Path, PathBuf};

use dsurf_engine::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Browser, WebEngine, WindowId};

/// Most links kept in one shared folder.
const MAX_LINKS: usize = 200;
/// File name ending of a shared folder.
pub(super) const EXT: &str = ".dsurf.json";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Link {
    pub title: String,
    pub url: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(super) struct SharedFile {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub links: Vec<Link>,
}

/// The first cloud-drive folder found on this computer: (label, path).
pub(super) fn cloud_root() -> Option<(String, PathBuf)> {
    let env = |k: &str| {
        std::env::var_os(k)
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
    };
    let home = env("USERPROFILE").or_else(|| env("HOME"));
    let mut tries: Vec<(&str, Option<PathBuf>)> = vec![
        ("OneDrive", env("OneDriveCommercial")),
        ("OneDrive", env("OneDrive")),
        ("OneDrive", env("OneDriveConsumer")),
        ("Google Drive", Some(PathBuf::from("G:\\My Drive"))),
    ];
    if let Some(h) = &home {
        tries.push(("Dropbox", Some(h.join("Dropbox"))));
        tries.push(("iCloud Drive", Some(h.join("iCloudDrive"))));
        tries.push(("Google Drive", Some(h.join("Google Drive"))));
    }
    tries
        .into_iter()
        .find_map(|(l, p)| p.filter(|p| p.is_dir()).map(|p| (l.to_owned(), p)))
}

/// A file name for folder `name` (letters, digits, spaces, - and _).
pub(super) fn file_name(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || " -_".contains(c) {
                c
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let clean: String = clean.chars().take(60).collect();
    format!("{}{EXT}", if clean.is_empty() { "Shared" } else { &clean })
}

pub(super) fn is_shared_feed(feed: &str) -> bool {
    feed.starts_with("file:") && feed.ends_with(EXT)
}

pub(super) fn path_of(feed: &str) -> Option<PathBuf> {
    url::Url::parse(feed).ok()?.to_file_path().ok()
}

pub(super) fn read(path: &Path) -> Option<SharedFile> {
    let b = std::fs::read(path).ok()?;
    serde_json::from_slice(&b).ok()
}

/// Write through a temp file (the drive app never syncs half a file).
pub(super) fn write(path: &Path, f: &SharedFile) -> std::io::Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(f).unwrap_or_default())?;
    std::fs::rename(tmp, path)
}

/// The links of a shared folder file, as live-folder items (title, url).
pub(super) fn items(path: &Path) -> Vec<(String, String)> {
    read(path)
        .map(|f| f.links.into_iter().map(|l| (l.title, l.url)).collect())
        .unwrap_or_default()
}

/// Add `url` to the file (read first: others may have changed it).
pub(super) fn add(path: &Path, title: &str, url: &str) -> std::io::Result<bool> {
    let mut f = read(path).unwrap_or_default();
    if f.links.iter().any(|l| l.url == url) {
        return Ok(false);
    }
    let title = if title.trim().is_empty() {
        url
    } else {
        title.trim()
    };
    f.links.insert(
        0,
        Link {
            title: title.chars().take(200).collect(),
            url: url.to_owned(),
        },
    );
    f.links.truncate(MAX_LINKS);
    write(path, &f)?;
    Ok(true)
}

pub(super) fn remove(path: &Path, url: &str) -> std::io::Result<()> {
    let mut f = read(path).unwrap_or_default();
    f.links.retain(|l| l.url != url);
    write(path, &f)
}

impl Browser {
    /// The shared-folder file of folder `id` in `window`, if it is one.
    fn shared_path(&mut self, window: WindowId, id: u32) -> Option<PathBuf> {
        let feed = self
            .windows
            .get(&window)?
            .live_folders()
            .into_iter()
            .find(|(f, _)| *f == id)?
            .1;
        is_shared_feed(&feed).then(|| path_of(&feed)).flatten()
    }

    fn shared_refresh(&mut self, window: WindowId, id: u32) {
        if let Some(p) = self.shared_path(window, id) {
            self.live_items.insert(id, (items(&p), super::now_secs()));
        }
        self.dirty.insert(window);
    }

    pub(super) fn run_shared(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        cmd: &str,
        v: &Value,
    ) -> Option<bool> {
        let s = |k: &str| {
            v.get(k)
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_owned()
        };
        let folder = v
            .get("folder")
            .and_then(Value::as_u64)
            .and_then(|f| u32::try_from(f).ok());
        Some(match cmd {
            // A new shared folder in the cloud drive ("dsurf shared").
            "shared_folder_new" => {
                let name = s("text");
                if name.is_empty() {
                    return Some(false);
                }
                let Some((label, root)) = cloud_root() else {
                    self.toast(
                        engine,
                        window,
                        "No OneDrive, Google Drive or Dropbox folder found on this computer",
                    );
                    return Some(false);
                };
                let path = root.join("dsurf shared").join(file_name(&name));
                if !path.exists() {
                    let f = SharedFile {
                        name: name.clone(),
                        links: Vec::new(),
                    };
                    if let Err(e) = write(&path, &f) {
                        self.toast(engine, window, &format!("Could not create it: {e}"));
                        return Some(false);
                    }
                }
                let Ok(feed) = url::Url::from_file_path(&path) else {
                    return Some(false);
                };
                let Some(id) = self
                    .windows
                    .get_mut(&window)
                    .map(|m| m.add_live_folder(&name, feed.as_str()))
                else {
                    return Some(false);
                };
                self.shared_refresh(window, id);
                self.toast(
                    engine,
                    window,
                    &format!("Shared folder made in {label} › dsurf shared. Share that file with your team in {label}; drop links on the folder to add them."),
                );
                true
            }
            // Someone shared a folder with you: add its file.
            "shared_folder_join" => {
                let raw = s("text").trim_matches('"').to_owned();
                let mut path = if raw.starts_with("file:") {
                    path_of(&raw).unwrap_or_default()
                } else {
                    PathBuf::from(&raw)
                };
                if path.is_dir() {
                    // A folder: its first shared-folder file.
                    path = std::fs::read_dir(&path)
                        .ok()
                        .and_then(|d| {
                            d.flatten()
                                .map(|e| e.path())
                                .find(|p| p.to_string_lossy().ends_with(EXT))
                        })
                        .unwrap_or(path);
                }
                let Some(f) = path
                    .to_string_lossy()
                    .ends_with(EXT)
                    .then(|| read(&path))
                    .flatten()
                else {
                    self.toast(engine, window, "Paste the path of a .dsurf.json file (or its folder) from your cloud drive");
                    return Some(false);
                };
                let Ok(feed) = url::Url::from_file_path(&path) else {
                    return Some(false);
                };
                let name = if f.name.trim().is_empty() {
                    path.file_name()
                        .map(|n| n.to_string_lossy().trim_end_matches(EXT).to_owned())
                        .unwrap_or_else(|| "Shared".into())
                } else {
                    f.name.clone()
                };
                let Some(id) = self
                    .windows
                    .get_mut(&window)
                    .map(|m| m.add_live_folder(&name, feed.as_str()))
                else {
                    return Some(false);
                };
                self.shared_refresh(window, id);
                self.toast(engine, window, &format!("Added the shared folder “{name}”"));
                true
            }
            "shared_add" => {
                let url = s("url");
                if !(url.starts_with("https://") || url.starts_with("http://")) {
                    return Some(false);
                }
                let Some(id) = folder else { return Some(false) };
                let Some(p) = self.shared_path(window, id) else {
                    return Some(false);
                };
                match add(&p, &s("title"), &url) {
                    Ok(true) => self.toast(engine, window, "Added to the shared folder"),
                    Ok(false) => self.toast(engine, window, "Already in the shared folder"),
                    Err(e) => self.toast(engine, window, &format!("Could not add it: {e}")),
                }
                self.shared_refresh(window, id);
                false
            }
            // Folder menu: the page in front goes into the shared folder.
            "shared_add_page" => {
                let Some(id) = folder else { return Some(false) };
                let Some(t) = self
                    .windows
                    .get(&window)
                    .and_then(dsurf_tabs::model::Model::active)
                else {
                    return Some(false);
                };
                let Ok(st) = engine.tab_state(t) else {
                    return Some(false);
                };
                let cur = st.current().clone();
                let v = json!({"folder": id, "url": cur.url, "title": cur.title});
                return self.run_shared(engine, window, "shared_add", &v);
            }
            "shared_remove" => {
                let Some(id) = folder else { return Some(false) };
                if let Some(p) = self.shared_path(window, id) {
                    let _ = remove(&p, &s("url"));
                }
                self.shared_refresh(window, id);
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
    fn names_and_files() {
        assert_eq!(file_name("Team: links/Q4"), "Team links Q4.dsurf.json");
        assert_eq!(file_name("  "), "Shared.dsurf.json");
        let dir = std::env::temp_dir().join(format!("dsurf-shared-{}", std::process::id()));
        let p = dir.join("Team.dsurf.json");
        assert!(add(&p, "Docs", "https://example.com/docs").unwrap());
        assert!(!add(&p, "Docs", "https://example.com/docs").unwrap());
        add(&p, "", "https://example.com/b").unwrap();
        assert_eq!(
            items(&p)[0],
            (
                "https://example.com/b".into(),
                "https://example.com/b".into()
            )
        );
        remove(&p, "https://example.com/docs").unwrap();
        assert_eq!(items(&p).len(), 1);
        let feed = url::Url::from_file_path(&p).unwrap();
        assert!(is_shared_feed(feed.as_str()));
        assert_eq!(path_of(feed.as_str()).unwrap(), p);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
