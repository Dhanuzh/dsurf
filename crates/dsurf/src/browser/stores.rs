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
    dir: PathBuf,
}

impl ProfileStore {
    fn load(dir: PathBuf) -> Self {
        Self {
            history: History::load(&dir.join(HISTORY_FILE)),
            bookmarks: Bookmarks::load(&dir.join(BOOKMARKS_FILE)),
            page_text: super::pagetext::PageText::load(&dir.join(PAGE_TEXT_FILE)),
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
