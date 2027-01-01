//! Browsing history: visited pages with title, visit count and last visit,
//! searched by the address bar. Stored as JSON in the profile, capped.
//! Agent-profile and internal pages are not recorded by the caller.

use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// Most entries kept (least recently visited dropped first).
pub const MAX_ENTRIES: usize = 5000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Visit {
    pub url: String,
    pub title: String,
    pub visits: u32,
    /// Unix seconds.
    pub last: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct History {
    entries: HashMap<String, Visit>,
}

/// Whether `url` is a page of `site` or one of its subdomains.
fn on_site(url: &str, site: &str) -> bool {
    crate::omnibox::host_of(url).is_some_and(|h| {
        let h = h.to_ascii_lowercase();
        h.strip_suffix(site)
            .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
    })
}

impl History {
    pub fn load(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        let tmp = path.with_extension("tmp");
        std::fs::write(
            &tmp,
            serde_json::to_vec(self).map_err(std::io::Error::other)?,
        )?;
        std::fs::rename(tmp, path)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Record a visit (http(s) only).
    pub fn visit(&mut self, url: &str, title: &str, now: u64) {
        if !(url.starts_with("https://") || url.starts_with("http://")) {
            return;
        }
        let e = self.entries.entry(url.to_owned()).or_insert_with(|| Visit {
            url: url.to_owned(),
            title: String::new(),
            visits: 0,
            last: now,
        });
        e.visits += 1;
        e.last = now;
        if !title.is_empty() {
            title.clone_into(&mut e.title);
        }
        if self.entries.len() > MAX_ENTRIES {
            let mut by_age: Vec<(u64, String)> = self
                .entries
                .values()
                .map(|v| (v.last, v.url.clone()))
                .collect();
            by_age.sort_unstable();
            for (_, u) in by_age.into_iter().take(self.entries.len() - MAX_ENTRIES) {
                self.entries.remove(&u);
            }
        }
    }

    /// Merge visits read from another browser (`(url, title, unix secs)`),
    /// then keep the newest [`MAX_ENTRIES`]. Returns pages added or updated.
    pub fn import(&mut self, visits: impl IntoIterator<Item = (String, String, u64)>) -> usize {
        let mut n = 0;
        for (url, title, at) in visits {
            if !(url.starts_with("https://") || url.starts_with("http://")) {
                continue;
            }
            n += 1;
            let e = self.entries.entry(url.clone()).or_insert_with(|| Visit {
                url,
                title: String::new(),
                visits: 0,
                last: at,
            });
            e.visits += 1;
            if at >= e.last || e.title.is_empty() {
                if !title.is_empty() {
                    e.title = title;
                }
                e.last = e.last.max(at);
            }
        }
        if self.entries.len() > MAX_ENTRIES {
            let mut by_age: Vec<(u64, String)> = self
                .entries
                .values()
                .map(|v| (v.last, v.url.clone()))
                .collect();
            by_age.sort_unstable();
            for (_, u) in by_age.into_iter().take(self.entries.len() - MAX_ENTRIES) {
                self.entries.remove(&u);
            }
        }
        n
    }

    /// Update the title of a visited page.
    pub fn get(&self, url: &str) -> Option<&Visit> {
        self.entries.get(url)
    }

    pub fn set_title(&mut self, url: &str, title: &str) {
        if let Some(e) = self.entries.get_mut(url)
            && !title.is_empty()
        {
            title.clone_into(&mut e.title);
        }
    }

    pub fn remove(&mut self, url: &str) {
        self.entries.remove(url);
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Forget pages last visited at or after `since` (Unix seconds).
    pub fn clear_since(&mut self, since: u64) -> usize {
        let before = self.entries.len();
        self.entries.retain(|_, v| v.last < since);
        before - self.entries.len()
    }

    /// Forget every page of `site` and its subdomains; the pages forgotten.
    pub fn forget_site(&mut self, site: &str) -> Vec<String> {
        let gone: Vec<String> = self
            .entries
            .keys()
            .filter(|u| on_site(u, site))
            .cloned()
            .collect();
        for u in &gone {
            self.entries.remove(u);
        }
        gone
    }

    /// Best matches for `q`: every word must appear in the URL or title;
    /// ranked by frecency (visits, recency) and host-prefix matches.
    /// All visits to pages on `host` (www. ignored).
    pub fn host_visits(&self, host: &str) -> u32 {
        let want = host.trim_start_matches("www.");
        self.entries
            .values()
            .filter(|v| {
                crate::omnibox::host_of(&v.url)
                    .is_some_and(|h| h.trim_start_matches("www.") == want)
            })
            .map(|v| v.visits)
            .sum()
    }

    /// Every page visited, in no order.
    pub fn all(&self) -> impl Iterator<Item = &Visit> {
        self.entries.values()
    }

    pub fn search(&self, q: &str, now: u64, limit: usize) -> Vec<Visit> {
        let words: Vec<String> = q.split_whitespace().map(str::to_lowercase).collect();
        let mut hits: Vec<(f64, &Visit)> = self
            .entries
            .values()
            .filter(|v| {
                let hay = format!("{} {}", v.url.to_lowercase(), v.title.to_lowercase());
                words.iter().all(|w| hay.contains(w.as_str()))
            })
            .map(|v| {
                let age_days = now.saturating_sub(v.last) as f64 / 86_400.0;
                let mut score = f64::from(v.visits).ln_1p() * 10.0 / (1.0 + age_days / 7.0);
                if let Some(first) = words.first() {
                    let host = v
                        .url
                        .split("://")
                        .nth(1)
                        .unwrap_or("")
                        .trim_start_matches("www.");
                    if host.starts_with(first.as_str()) {
                        score += 20.0;
                    }
                }
                (score, v)
            })
            .collect();
        hits.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| b.1.last.cmp(&a.1.last)));
        hits.into_iter()
            .take(limit)
            .map(|(_, v)| v.clone())
            .collect()
    }

    /// Most visited sites (one entry per host, its most visited page
    /// shown as the site's root), for the start page.
    pub fn top_sites(&self, limit: usize) -> Vec<Visit> {
        let mut by_host: HashMap<String, (u32, u64, String)> = HashMap::new();
        for v in self.entries.values() {
            let Some(rest) = v.url.split("://").nth(1) else {
                continue;
            };
            let host = rest.split('/').next().unwrap_or("").to_owned();
            if host.is_empty() {
                continue;
            }
            let e = by_host.entry(host).or_insert((0, 0, String::new()));
            e.0 += v.visits;
            if v.last >= e.1 {
                e.1 = v.last;
                if e.2.is_empty() || v.url.len() < e.2.len() {
                    e.2.clone_from(&v.title);
                }
            }
        }
        let mut list: Vec<(String, (u32, u64, String))> = by_host.into_iter().collect();
        list.sort_by(|a, b| b.1.0.cmp(&a.1.0).then_with(|| b.1.1.cmp(&a.1.1)));
        list.into_iter()
            .take(limit)
            .map(|(host, (visits, last, title))| Visit {
                url: format!("https://{host}/"),
                title: if title.is_empty() { host } else { title },
                visits,
                last,
            })
            .collect()
    }

    /// Most recent visits first.
    pub fn recent(&self, limit: usize) -> Vec<Visit> {
        let mut v: Vec<&Visit> = self.entries.values().collect();
        v.sort_by_key(|e| std::cmp::Reverse(e.last));
        v.into_iter().take(limit).cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_and_ranks() {
        let mut h = History::default();
        let now = 100_000_000;
        for _ in 0..5 {
            h.visit("https://github.com/servo/servo", "Servo", now);
        }
        h.visit(
            "https://example.com/github-notes",
            "Notes about GitHub",
            now - 86_400 * 30,
        );
        h.visit("about:blank", "", now);
        h.visit("chrome://version", "", now);
        assert_eq!(h.len(), 2, "internal pages are not history");
        let r = h.search("git", now, 10);
        assert_eq!(
            r[0].url, "https://github.com/servo/servo",
            "host prefix + frecency first"
        );
        assert_eq!(h.search("servo servo", now, 10).len(), 1);
        assert!(h.search("nothing-like-this", now, 10).is_empty());
        assert_eq!(h.recent(1)[0].url, "https://github.com/servo/servo");
    }

    #[test]
    fn caps_and_persists() {
        let mut h = History::default();
        for i in 0..(MAX_ENTRIES + 10) {
            h.visit(&format!("https://site{i}.test/"), "", i as u64);
        }
        assert_eq!(h.len(), MAX_ENTRIES);
        assert!(h.search("site0.test", 0, 5).is_empty(), "oldest dropped");
        let dir = std::env::temp_dir().join(format!("dsurf-hist-{}", std::process::id()));
        h.save(&dir.join("h.json")).unwrap();
        assert_eq!(History::load(&dir.join("h.json")).len(), MAX_ENTRIES);
        let _ = std::fs::remove_dir_all(dir);
    }
}
