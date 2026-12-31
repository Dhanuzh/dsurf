//! Per-profile data kept by dsurf itself: browsing history and bookmarks.
//! Each profile (`""` = the default) has its own files in its own
//! directory, so a Work space never sees the Personal space's history.

use std::collections::HashMap;
use std::path::PathBuf;

use dsurf_tabs::bookmarks::Bookmarks;
use dsurf_tabs::history::History;

use crate::{log, prefs};

pub(crate) const HISTORY_FILE: &str = "dsurf-history.json";
pub(crate) const BOOKMARKS_FILE: &str = "dsurf-bookmarks.json";
/// Each site's own icon address, as its pages last gave it (sites whose
/// icon is not at /favicon.ico still get theirs on the Start page).
pub(crate) const FAVICONS_FILE: &str = "dsurf-favicons.json";
/// Sites remembered in FAVICONS_FILE at most (the oldest go first).
const FAVICONS_MAX: usize = 600;
/// Page text for full-text history search (gzip).
pub(crate) const PAGE_TEXT_FILE: &str = "dsurf-page-text.json.gz";

#[derive(Debug, Default)]
pub(crate) struct ProfileStore {
    pub history: History,
    pub history_dirty: u32,
    pub bookmarks: Bookmarks,
    pub bookmarks_dirty: u32,
    pub page_text: super::pagetext::PageText,
    pub page_text_dirty: u32,
    /// Site (host) → icon URL, newest last.
    pub favicons: Vec<(String, String)>,
    pub favicons_dirty: u32,
    dir: PathBuf,
}

impl ProfileStore {
    fn load(dir: PathBuf) -> Self {
        Self {
            history: History::load(&dir.join(HISTORY_FILE)),
            bookmarks: Bookmarks::load(&dir.join(BOOKMARKS_FILE)),
            page_text: super::pagetext::PageText::load(&dir.join(PAGE_TEXT_FILE)),
            favicons: std::fs::read(dir.join(FAVICONS_FILE))
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default(),
            dir,
            ..Self::default()
        }
    }

    pub fn save(&mut self) {
        if self.dir.as_os_str().is_empty() {
            return;
        }
        // Serialized here, written by the background saver (the UI never
        // waits on the disk).
        let queue = |file: &str, json: serde_json::Result<Vec<u8>>, gzip: bool| match json {
            Ok(bytes) => crate::bgwrite::write(self.dir.join(file), bytes, gzip),
            Err(e) => log(&format!("dsurf: cannot save {file}: {e}")),
        };
        if self.history_dirty > 0 {
            queue(HISTORY_FILE, serde_json::to_vec(&self.history), false);
            self.history_dirty = 0;
        }
        if self.page_text_dirty > 0 {
            queue(PAGE_TEXT_FILE, serde_json::to_vec(&self.page_text), true);
            self.page_text_dirty = 0;
        }
        if self.bookmarks_dirty > 0 {
            queue(BOOKMARKS_FILE, serde_json::to_vec(&self.bookmarks), false);
            self.bookmarks_dirty = 0;
        }
        if self.favicons_dirty > 0 {
            queue(FAVICONS_FILE, serde_json::to_vec(&self.favicons), false);
            self.favicons_dirty = 0;
        }
    }

    /// Drop the page text and icon of `site`.
    pub fn forget_site_text(&mut self, site: &str) {
        self.page_text.forget_site(site);
        self.page_text_dirty += 1;
        self.favicons
            .retain(|(h, _)| h != site && !h.ends_with(&format!(".{site}")));
        self.favicons_dirty += 1;
    }

    /// Remember `icon` as the icon of `host` (https icons only).
    pub fn note_favicon(&mut self, host: &str, icon: &str) {
        let host = host.trim_start_matches("www.");
        if host.is_empty() || !icon.starts_with("https://") || icon.len() > 2048 {
            return;
        }
        if self
            .favicons
            .last()
            .is_some_and(|(h, i)| h == host && i == icon)
        {
            return;
        }
        self.favicons.retain(|(h, _)| h != host);
        self.favicons.push((host.to_owned(), icon.to_owned()));
        if self.favicons.len() > FAVICONS_MAX {
            let extra = self.favicons.len() - FAVICONS_MAX;
            self.favicons.drain(..extra);
        }
        self.favicons_dirty += 1;
    }

    /// The remembered icon of each of `hosts` that has one.
    pub fn favicons_for<'a>(
        &self,
        hosts: impl IntoIterator<Item = &'a str>,
    ) -> serde_json::Map<String, serde_json::Value> {
        let mut out = serde_json::Map::new();
        for h in hosts {
            if let Some((_, i)) = self.favicons.iter().rev().find(|(x, _)| x == h) {
                out.insert(h.to_owned(), i.clone().into());
            }
        }
        out
    }
}

/// Stores by profile id, loaded on first use.
#[derive(Debug, Default)]
pub(crate) struct Stores {
    /// Directory of the default profile (`<root>/Default`); empty = in memory.
    default_dir: PathBuf,
    map: HashMap<String, ProfileStore>,
}

impl Stores {
    pub fn set_default_dir(&mut self, dir: PathBuf) {
        self.default_dir = dir;
        self.map.clear();
    }

    fn dir_of(&self, key: &str) -> PathBuf {
        if self.default_dir.as_os_str().is_empty() {
            return PathBuf::new();
        }
        if key.is_empty() || !prefs::valid_profile_id(key) {
            return self.default_dir.clone();
        }
        self.default_dir
            .parent()
            .map(|r| r.join(prefs::profile_dir(key)))
            .unwrap_or_default()
    }

    /// Directory of profile `key`'s own files (empty = in memory).
    pub fn dir(&self, key: &str) -> PathBuf {
        self.dir_of(key)
    }

    /// The store of profile `key` (`""` = default).
    pub fn get(&mut self, key: &str) -> &mut ProfileStore {
        let key = if prefs::valid_profile_id(key) {
            key
        } else {
            ""
        };
        if !self.map.contains_key(key) {
            let dir = self.dir_of(key);
            let s = if dir.as_os_str().is_empty() {
                ProfileStore::default()
            } else {
                ProfileStore::load(dir)
            };
            self.map.insert(key.to_owned(), s);
        }
        self.map.get_mut(key).expect("inserted above")
    }

    /// The store of `key` if already loaded.
    pub fn peek(&self, key: &str) -> Option<&ProfileStore> {
        self.map.get(if prefs::valid_profile_id(key) {
            key
        } else {
            ""
        })
    }

    pub fn save_all(&mut self) {
        for s in self.map.values_mut() {
            s.save();
        }
    }

    /// Forget a deleted profile's store without saving it.
    pub fn drop_profile(&mut self, key: &str) {
        self.map.remove(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn favicons_remembered_per_site() {
        let mut s = ProfileStore::default();
        s.note_favicon("www.example.com", "https://cdn.example.com/a.png");
        s.note_favicon("other.org", "http://other.org/x.ico"); // not https: ignored
        s.note_favicon("example.com", "https://cdn.example.com/b.png");
        assert_eq!(s.favicons.len(), 1);
        let m = s.favicons_for(["example.com", "other.org"]);
        assert_eq!(m["example.com"], "https://cdn.example.com/b.png");
        assert!(!m.contains_key("other.org"));
        for i in 0..(FAVICONS_MAX + 5) {
            s.note_favicon(&format!("s{i}.test"), "https://i.test/f.ico");
        }
        assert_eq!(s.favicons.len(), FAVICONS_MAX);
        assert!(
            s.favicons_for(["example.com"]).is_empty(),
            "oldest dropped first"
        );
    }
}
