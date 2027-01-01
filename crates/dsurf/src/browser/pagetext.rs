//! Full-text history: the first few thousand characters of each page you
//! visit, so history search finds a page by words that were on it. Kept
//! per profile, compressed, on this computer only; never for private
//! windows; cleared with the history.

use std::collections::HashMap;
use std::io::Read as _;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// Characters kept per page.
const PER_PAGE: usize = 3000;
/// Pages kept (the least recently seen go first).
const MAX_PAGES: usize = 2000;

#[derive(Debug, Default, Serialize, Deserialize)]
pub(crate) struct PageText {
    /// url → (last seen, lower-cased text)
    pages: HashMap<String, (u64, String)>,
}

/// Lower-cased, single-spaced, at most `PER_PAGE` characters.
fn normalize(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
        .chars()
        .take(PER_PAGE)
        .collect()
}

impl PageText {
    pub fn load(path: &Path) -> Self {
        let Ok(raw) = std::fs::read(path) else {
            return Self::default();
        };
        let mut json = Vec::new();
        if flate2::read::GzDecoder::new(&raw[..])
            .read_to_end(&mut json)
            .is_err()
        {
            return Self::default();
        }
        serde_json::from_slice(&json).unwrap_or_default()
    }

    pub fn set(&mut self, url: &str, text: &str, now: u64) {
        let t = normalize(text);
        if t.len() < 20 {
            return;
        }
        self.pages.insert(url.to_owned(), (now, t));
        if self.pages.len() > MAX_PAGES {
            let mut by_age: Vec<(u64, String)> = self
                .pages
                .iter()
                .map(|(u, (at, _))| (*at, u.clone()))
                .collect();
            by_age.sort();
            for (_, u) in by_age.into_iter().take(self.pages.len() - MAX_PAGES) {
                self.pages.remove(&u);
            }
        }
    }

    /// Where `q` stands in the remembered text of `url`, with some words
    /// around it.
    pub fn snippet(&self, url: &str, q: &str) -> Option<String> {
        let (_, text) = self.pages.get(url)?;
        let at = text.find(&q.to_lowercase())?;
        let from = text[..at].char_indices().rev().take(50).last();
        let from = from.map_or(at, |(i, _)| i);
        Some(text[from..].chars().take(130 + q.len()).collect())
    }

    /// The remembered text of `url` (lower-cased).
    pub fn text(&self, url: &str) -> Option<&str> {
        self.pages.get(url).map(|(_, t)| t.as_str())
    }

    pub fn remove(&mut self, url: &str) {
        self.pages.remove(url);
    }

    /// Forget the text of every page of `site`.
    pub fn forget_site(&mut self, site: &str) {
        self.pages
            .retain(|u, _| !crate::prefs::url_on_site(u, site));
    }

    pub fn clear(&mut self) {
        self.pages.clear();
    }

    /// Pages whose text holds every word of `q` (3+ letters in all),
    /// most recently seen first.
    pub fn search(&self, q: &str, limit: usize) -> Vec<String> {
        let words: Vec<String> = q
            .split_whitespace()
            .map(str::to_lowercase)
            .filter(|w| !w.is_empty())
            .collect();
        if words.iter().map(String::len).sum::<usize>() < 3 {
            return Vec::new();
        }
        let mut hits: Vec<(u64, &String)> = self
            .pages
            .iter()
            .filter(|(_, (_, t))| words.iter().all(|w| t.contains(w.as_str())))
            .map(|(u, (at, _))| (*at, u))
            .collect();
        hits.sort_by_key(|h| std::cmp::Reverse(h.0));
        hits.into_iter()
            .take(limit)
            .map(|(_, u)| u.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_pages_by_their_words() {
        let mut p = PageText::default();
        p.set(
            "https://a/",
            "The Rainbow is an optical   phenomenon caused by refraction",
            1,
        );
        p.set(
            "https://b/",
            "Weather today: rain and wind, nothing optical about it",
            2,
        );
        assert_eq!(p.search("optical", 5), ["https://b/", "https://a/"]);
        assert_eq!(p.search("Rainbow refraction", 5), ["https://a/"]);
        assert!(p.search("ra", 5).is_empty());
        let dir = std::env::temp_dir().join(format!("dsurf-pagetext-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("t.gz");
        crate::bgwrite::write_now(&f, &serde_json::to_vec(&p).unwrap(), true).unwrap();
        assert_eq!(PageText::load(&f).search("refraction", 5), ["https://a/"]);
        p.clear();
        assert!(p.search("optical", 5).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
