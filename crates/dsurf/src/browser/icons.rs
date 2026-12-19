//! Site icons as the engine drew them, kept per site so the sidebar paints
//! a tab's icon at once (from memory, also right after start) instead of
//! fetching `/favicon.ico` and popping it in.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;

use base64::Engine as _;
use dsurf_engine::WindowId;

/// Sites kept; the oldest go first.
const MAX: usize = 400;

#[derive(Default)]
pub struct Icons {
    path: Option<PathBuf>,
    /// Site (host without `www.`) → `data:image/png;base64,…`.
    map: HashMap<String, String>,
    /// Oldest first.
    order: VecDeque<String>,
    /// Sites each window's sidebar already has.
    sent: HashMap<WindowId, HashSet<String>>,
}

/// The key the sidebar uses too (`Fav.svelte`): host without `www.`.
pub fn site_of(url: &str) -> Option<String> {
    let u = url::Url::parse(url).ok()?;
    if !matches!(u.scheme(), "http" | "https") {
        return None;
    }
    Some(u.host_str()?.trim_start_matches("www.").to_owned())
}

impl Icons {
    pub fn load(path: PathBuf) -> Self {
        let list: Vec<(String, String)> = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let mut icons = Icons {
            path: Some(path),
            ..Default::default()
        };
        for (site, data) in list {
            if data.starts_with("data:image/png;base64,") && !icons.map.contains_key(&site) {
                icons.order.push_back(site.clone());
                icons.map.insert(site, data);
            }
        }
        icons
    }

    /// Note a site's icon. Returns true when it is new or changed.
    pub fn put(&mut self, site: &str, png: &[u8], save: bool) -> bool {
        let data = format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(png)
        );
        if self.map.get(site) == Some(&data) {
            return false;
        }
        if self.map.insert(site.to_owned(), data).is_none() {
            self.order.push_back(site.to_owned());
        }
        while self.order.len() > MAX {
            if let Some(old) = self.order.pop_front() {
                self.map.remove(&old);
            }
        }
        for sent in self.sent.values_mut() {
            sent.remove(site);
        }
        if save {
            self.save();
        }
        true
    }

    fn save(&self) {
        let Some(path) = &self.path else {
            return;
        };
        let list: Vec<(&String, &String)> = self
            .order
            .iter()
            .filter_map(|s| self.map.get(s).map(|d| (s, d)))
            .collect();
        if let Ok(bytes) = serde_json::to_vec(&list) {
            crate::bgwrite::write(path.clone(), bytes, false);
        }
    }

    /// Icons of `sites` this window's sidebar does not have yet, as a JS
    /// object literal, or None when there are none.
    pub fn unsent<'a>(
        &mut self,
        window: WindowId,
        sites: impl Iterator<Item = &'a str>,
    ) -> Option<String> {
        let sent = self.sent.entry(window).or_default();
        let mut out = serde_json::Map::new();
        for site in sites {
            if sent.contains(site) {
                continue;
            }
            if let Some(data) = self.map.get(site) {
                sent.insert(site.to_owned());
                out.insert(site.to_owned(), data.clone().into());
            }
        }
        (!out.is_empty()).then(|| serde_json::Value::Object(out).to_string())
    }

    /// The sidebar reloaded: it has nothing.
    pub fn forget_window(&mut self, window: WindowId) {
        self.sent.remove(&window);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_newest_and_sends_once() {
        let mut i = Icons::default();
        assert!(i.put("a.test", b"png", false));
        assert!(!i.put("a.test", b"png", false));
        let w = WindowId(1);
        assert!(i.unsent(w, ["a.test", "b.test"].into_iter()).is_some());
        assert!(i.unsent(w, ["a.test"].into_iter()).is_none());
        assert!(i.put("a.test", b"new", false));
        assert!(i.unsent(w, ["a.test"].into_iter()).is_some());
        assert_eq!(site_of("https://www.a.test/x").as_deref(), Some("a.test"));
        assert_eq!(site_of("dsurf://x"), None);
    }
}
