//! Bookmarks: a tree of folders and links, stored as JSON in the profile.
//! Filled by Ctrl+D and by importing from other browsers; shown in the
//! Library and searched by the address bar.

use std::path::Path;

use serde::{Deserialize, Serialize};

/// Most nodes kept (folders included); imports stop adding past this.
pub const MAX_NODES: usize = 60_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Node {
    pub id: u64,
    pub title: String,
    /// `None` for a folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Node>,
    /// Unix seconds.
    #[serde(default)]
    pub added: u64,
}

impl Node {
    pub fn is_folder(&self) -> bool {
        self.url.is_none()
    }

    fn count(&self) -> usize {
        1 + self.children.iter().map(Node::count).sum::<usize>()
    }
}

/// A link to add: a folder (`url: None`) carries its children.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    Folder { title: String, children: Vec<Item> },
    Link { title: String, url: String },
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Bookmarks {
    #[serde(default)]
    next_id: u64,
    #[serde(default)]
    pub roots: Vec<Node>,
}

/// A search hit: the link and the folder path it sits in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Hit {
    pub id: u64,
    pub title: String,
    pub url: String,
    pub path: String,
}

impl Bookmarks {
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

    fn id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    pub fn len(&self) -> usize {
        self.roots.iter().map(Node::count).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.roots.is_empty()
    }

    /// Links only (folders not counted).
    pub fn links(&self) -> usize {
        fn walk(n: &[Node]) -> usize {
            n.iter()
                .map(|x| if x.is_folder() { walk(&x.children) } else { 1 })
                .sum()
        }
        walk(&self.roots)
    }

    /// The bookmark of `url`, if any (first found).
    pub fn find_url(&self, url: &str) -> Option<u64> {
        fn walk(n: &[Node], url: &str) -> Option<u64> {
            n.iter().find_map(|x| {
                if x.url.as_deref() == Some(url) {
                    Some(x.id)
                } else {
                    walk(&x.children, url)
                }
            })
        }
        walk(&self.roots, url)
    }

    /// Node `id` anywhere in the tree.
    pub fn node(&self, id: u64) -> Option<&Node> {
        fn walk(n: &[Node], id: u64) -> Option<&Node> {
            n.iter().find_map(|x| {
                if x.id == id {
                    Some(x)
                } else {
                    walk(&x.children, id)
                }
            })
        }
        walk(&self.roots, id)
    }

    /// Add a link at the top level; returns its id.
    pub fn add(&mut self, title: &str, url: &str, now: u64) -> u64 {
        let id = self.id();
        self.roots.push(Node {
            id,
            title: title.to_owned(),
            url: Some(url.to_owned()),
            children: Vec::new(),
            added: now,
        });
        id
    }

    /// Remove node `id` (and a folder's contents). True when found.
    pub fn remove(&mut self, id: u64) -> bool {
        fn walk(n: &mut Vec<Node>, id: u64) -> bool {
            if let Some(i) = n.iter().position(|x| x.id == id) {
                n.remove(i);
                return true;
            }
            n.iter_mut().any(|x| walk(&mut x.children, id))
        }
        walk(&mut self.roots, id)
    }

    pub fn rename(&mut self, id: u64, title: &str) -> bool {
        fn walk(n: &mut [Node], id: u64, title: &str) -> bool {
            n.iter_mut().any(|x| {
                if x.id == id {
                    title.clone_into(&mut x.title);
                    true
                } else {
                    walk(&mut x.children, id, title)
                }
            })
        }
        walk(&mut self.roots, id, title)
    }

    /// Add `items` inside a new top-level folder `title`; returns how many
    /// links were added. Links already bookmarked anywhere are skipped.
    pub fn import(&mut self, title: &str, items: Vec<Item>, now: u64) -> usize {
        let mut have = std::collections::HashSet::new();
        fn urls(n: &[Node], out: &mut std::collections::HashSet<String>) {
            for x in n {
                if let Some(u) = &x.url {
                    out.insert(u.clone());
                }
                urls(&x.children, out);
            }
        }
        urls(&self.roots, &mut have);
        let mut budget = MAX_NODES.saturating_sub(self.len());
        let mut added = 0;
        let children = self.build(items, now, &mut have, &mut budget, &mut added);
        if !children.is_empty() {
            let id = self.id();
            self.roots.push(Node {
                id,
                title: title.to_owned(),
                url: None,
                children,
                added: now,
            });
        }
        added
    }

    fn build(
        &mut self,
        items: Vec<Item>,
        now: u64,
        have: &mut std::collections::HashSet<String>,
        budget: &mut usize,
        added: &mut usize,
    ) -> Vec<Node> {
        let mut out = Vec::new();
        for it in items {
            if *budget == 0 {
                break;
            }
            match it {
                Item::Folder { title, children } => {
                    *budget -= 1;
                    let kids = self.build(children, now, have, budget, added);
                    if !kids.is_empty() {
                        let id = self.id();
                        out.push(Node {
                            id,
                            title,
                            url: None,
                            children: kids,
                            added: now,
                        });
                    }
                }
                Item::Link { title, url } => {
                    if !have.insert(url.clone()) {
                        continue;
                    }
                    *budget -= 1;
                    *added += 1;
                    let id = self.id();
                    out.push(Node {
                        id,
                        title,
                        url: Some(url),
                        children: Vec::new(),
                        added: now,
                    });
                }
            }
        }
        out
    }

    /// Links whose title or URL holds every word of `q`, best first.
    pub fn search(&self, q: &str, limit: usize) -> Vec<Hit> {
        let words: Vec<String> = q.split_whitespace().map(str::to_lowercase).collect();
        if words.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<(u32, Hit)> = Vec::new();
        fn walk(n: &[Node], path: &str, words: &[String], hits: &mut Vec<(u32, Hit)>) {
            for x in n {
                match &x.url {
                    None => {
                        let p = if path.is_empty() {
                            x.title.clone()
                        } else {
                            format!("{path} / {}", x.title)
                        };
                        walk(&x.children, &p, words, hits);
                    }
                    Some(u) => {
                        let t = x.title.to_lowercase();
                        let ul = u.to_lowercase();
                        if words.iter().all(|w| t.contains(w) || ul.contains(w)) {
                            let host = ul.split("://").nth(1).unwrap_or("");
                            let score = u32::from(words.iter().any(|w| {
                                host.starts_with(w.as_str())
                                    || host.starts_with(&format!("www.{w}"))
                            })) * 4
                                + u32::from(words.iter().any(|w| t.starts_with(w.as_str()))) * 2;
                            hits.push((
                                score,
                                Hit {
                                    id: x.id,
                                    title: x.title.clone(),
                                    url: u.clone(),
                                    path: path.to_owned(),
                                },
                            ));
                        }
                    }
                }
            }
        }
        walk(&self.roots, "", &words, &mut hits);
        hits.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| a.1.title.len().cmp(&b.1.title.len()))
        });
        hits.into_iter().take(limit).map(|(_, h)| h).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(t: &str, u: &str) -> Item {
        Item::Link {
            title: t.into(),
            url: u.into(),
        }
    }

    #[test]
    fn import_nests_skips_duplicates_and_searches() {
        let mut b = Bookmarks::default();
        b.add("Rust", "https://www.rust-lang.org/", 1);
        let n = b.import(
            "Imported from Chrome",
            vec![
                link("Rust again", "https://www.rust-lang.org/"),
                Item::Folder {
                    title: "Dev".into(),
                    children: vec![
                        link("Docs", "https://docs.rs/"),
                        link("Crates", "https://crates.io/"),
                    ],
                },
                Item::Folder {
                    title: "Empty".into(),
                    children: vec![],
                },
            ],
            2,
        );
        assert_eq!(n, 2);
        assert_eq!(b.links(), 3);
        assert_eq!(b.roots.len(), 2);
        assert_eq!(
            b.roots[1].children.len(),
            1,
            "empty folder and duplicate dropped"
        );
        let hits = b.search("docs", 5);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, "Imported from Chrome / Dev");
        assert!(b.find_url("https://crates.io/").is_some());
        let id = b.find_url("https://docs.rs/").unwrap();
        assert!(b.remove(id));
        assert!(b.find_url("https://docs.rs/").is_none());
        let dir = std::env::temp_dir().join(format!("dsurf-bm-{}", std::process::id()));
        let p = dir.join("b.json");
        b.save(&p).unwrap();
        let back = Bookmarks::load(&p);
        assert_eq!(back.links(), 2);
        let _ = std::fs::remove_dir_all(dir);
    }
}
