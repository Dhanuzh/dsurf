//! Notes that belong to a page: a note's first link is the page it was
//! written about ("From this page" puts it there). Back on that page, the
//! sidebar shows the note. The link → notes index is built off the UI
//! thread from the notes folder, so notes edited elsewhere count too.

use std::collections::HashMap;

use super::notes::note_files;
use super::*;

/// How old the index may get before the notes folder is read again.
const INDEX_EVERY_SECS: u64 = 600;

/// Notes listed for one page at most.
const SHOWN: usize = 5;

/// Profile id → (when it was read, which pages have notes).
pub(super) type NoteIndexes = HashMap<String, (u64, NoteIndex)>;

/// Text of a note the command bar searches (the start of it).
const SEARCHED_CHARS: usize = 20_000;

/// A note about a page: its name in the notes folder and its text.
#[derive(Debug, Clone, PartialEq)]
struct PageNote {
    name: String,
    /// Name and text, in lower case.
    words: String,
}

/// Page and site → the notes about them (names in the notes folder).
#[derive(Debug, Default, Clone, PartialEq)]
pub struct NoteIndex {
    notes: Vec<PageNote>,
    pages: HashMap<String, Vec<String>>,
    sites: HashMap<String, Vec<String>>,
}

impl NoteIndex {
    fn add(&mut self, name: &str, text: &str) {
        let Some(url) = first_link(text) else { return };
        let Some((site, page)) = page_key(url) else {
            return;
        };
        let start: String = text.chars().take(SEARCHED_CHARS).collect();
        self.notes.push(PageNote {
            name: name.to_owned(),
            words: format!("{name}\n{start}").to_lowercase(),
        });
        self.pages.entry(page).or_default().push(name.to_owned());
        self.sites.entry(site).or_default().push(name.to_owned());
    }

    /// Notes that hold every word of `query`; a match in the name first.
    fn search(&self, query: &str, most: usize) -> Vec<&str> {
        let q = query.to_lowercase();
        let words: Vec<&str> = q.split_whitespace().collect();
        if words.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<(bool, &str)> = self
            .notes
            .iter()
            .filter(|n| words.iter().all(|w| n.words.contains(w)))
            .map(|n| {
                let name = n.name.to_lowercase();
                (!words.iter().all(|w| name.contains(w)), n.name.as_str())
            })
            .collect();
        hits.sort();
        hits.into_iter().take(most).map(|h| h.1).collect()
    }

    /// The notes about `url`: those of the page itself, then others of its
    /// site.
    fn of(&self, url: &str) -> Vec<(&str, bool)> {
        let Some((site, page)) = page_key(url) else {
            return Vec::new();
        };
        let here = self.pages.get(&page).map_or(&[][..], Vec::as_slice);
        let mut out: Vec<(&str, bool)> = here.iter().map(|n| (n.as_str(), true)).collect();
        if let Some(more) = self.sites.get(&site) {
            out.extend(
                more.iter()
                    .filter(|n| !here.contains(n))
                    .map(|n| (n.as_str(), false)),
            );
        }
        out
    }
}

/// The first web address in `text`.
fn first_link(text: &str) -> Option<&str> {
    let at = [text.find("https://"), text.find("http://")]
        .into_iter()
        .flatten()
        .min()?;
    let rest = &text[at..];
    let mut open = 0;
    let end = rest
        .char_indices()
        .find(|(_, c)| match c {
            '(' => {
                open += 1;
                false
            }
            // The one that ends "[text](address)", not one inside it.
            ')' => {
                open -= 1;
                open < 0
            }
            c => c.is_whitespace() || matches!(c, '<' | '>' | '"' | ']' | '`'),
        })
        .map_or(rest.len(), |(i, _)| i);
    Some(&rest[..end])
}

/// (site, page) of an address, without what does not change the page:
/// "www.", a jump to a heading, campaign tags, a slash at the end.
pub(super) fn page_key(url: &str) -> Option<(String, String)> {
    let site = omnibox::host_of(url)?
        .trim_start_matches("www.")
        .to_ascii_lowercase();
    if site.is_empty() || !url.starts_with("http") {
        return None;
    }
    let rest = url.split_once("://")?.1;
    let rest = rest.find(['/', '?', '#']).map_or("", |i| &rest[i..]);
    let (rest, hash) = rest.split_once('#').unwrap_or((rest, ""));
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let query: Vec<&str> = query
        .split('&')
        .filter(|p| {
            let k = p.split('=').next().unwrap_or("");
            !k.is_empty() && !k.starts_with("utm_") && !matches!(k, "fbclid" | "gclid" | "msclkid")
        })
        .collect();
    let mut page = format!("{site}{}", path.trim_end_matches('/'));
    if !query.is_empty() {
        page = format!("{page}?{}", query.join("&"));
    }
    // Some apps keep the page itself after the "#".
    if hash.starts_with('/') || hash.starts_with("!/") {
        page = format!("{page}#{hash}");
    }
    Some((site, page))
}

impl Browser {
    /// Read the notes of profile `key` again, off the UI thread.
    pub(super) fn index_notes(&mut self, key: &str) {
        if !self.note_indexing.insert(key.to_owned()) {
            // One is running: it may have missed this change.
            self.note_index_again.insert(key.to_owned());
            return;
        }
        let files = note_files(key);
        let key = key.to_owned();
        std::thread::spawn(move || {
            let mut index = NoteIndex::default();
            for (name, path) in files.list() {
                if let Ok(text) = std::fs::read_to_string(path) {
                    index.add(&name, &text);
                }
            }
            dsurf_engine_tauri::post_ui(move || on_op(Op::NoteIndex { key, index }));
        });
    }

    pub(super) fn on_note_index(&mut self, key: String, index: NoteIndex) {
        self.note_indexing.remove(&key);
        if self.note_index_again.remove(&key) {
            self.index_notes(&key);
        }
        let old = self
            .note_index
            .insert(key.clone(), (now_secs(), index.clone()));
        if old.is_none_or(|(_, o)| o != index) {
            let windows: Vec<WindowId> = self.windows.keys().copied().collect();
            for w in windows {
                if self.win_profile(w) == key {
                    self.dirty.insert(w);
                }
            }
        }
    }

    /// Heartbeat: read the notes of the profiles on screen now and then.
    pub(super) fn note_index_tick(&mut self) {
        let now = now_secs();
        let keys: HashSet<String> = self.windows.keys().map(|w| self.win_profile(*w)).collect();
        for key in keys {
            if self
                .note_index
                .get(&key)
                .is_none_or(|(at, _)| now.saturating_sub(*at) > INDEX_EVERY_SECS)
            {
                self.index_notes(&key);
            }
        }
    }

    /// For the command bar: notes about pages that hold the words typed.
    pub(super) fn page_notes_search(&self, key: &str, query: &str) -> Value {
        let Some((_, index)) = self.note_index.get(key) else {
            return json!([]);
        };
        index
            .search(query, SHOWN)
            .into_iter()
            .map(|name| json!({"name": name, "title": name.rsplit('/').next().unwrap_or(name)}))
            .collect()
    }

    /// For the sidebar: the notes about the page at `url`.
    pub(super) fn page_notes_json(&self, window: WindowId, url: &str) -> Value {
        let key = self.win_profile(window);
        let Some((_, index)) = self.note_index.get(&key) else {
            return json!([]);
        };
        index
            .of(url)
            .into_iter()
            .take(SHOWN)
            .map(|(name, here)| {
                let title = name.rsplit('/').next().unwrap_or(name);
                json!({"name": name, "title": title, "here": here})
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notes_first_link_is_its_page() {
        assert_eq!(
            first_link("# T\n\n[T](https://a.test/x_(y)?q=1)\n> http://b.test"),
            Some("https://a.test/x_(y)?q=1")
        );
        assert_eq!(
            first_link("see <http://a.test/b> ok"),
            Some("http://a.test/b")
        );
        assert_eq!(first_link("no link here"), None);
    }

    #[test]
    fn the_same_page_whatever_the_extras() {
        let k = |u: &str| page_key(u).map(|k| k.1);
        assert_eq!(k("https://www.A.test/x/"), k("http://a.test/x#part"));
        assert_eq!(
            k("https://a.test/x?utm_source=m&id=2"),
            k("https://a.test/x?id=2")
        );
        assert_ne!(k("https://a.test/x?id=1"), k("https://a.test/x?id=2"));
        assert_ne!(k("https://a.test/#/one"), k("https://a.test/#/two"));
        assert_eq!(k("https://a.test"), k("https://a.test/?"));
        assert_eq!(k("about:blank"), None);
    }

    #[test]
    fn notes_of_the_page_come_before_those_of_the_site() {
        let mut i = NoteIndex::default();
        i.add("Other", "[o](https://a.test/other)");
        i.add("Work/Here", "[h](https://a.test/here)");
        i.add("Elsewhere", "[e](https://b.test/here)");
        i.add("Plain", "no page");
        assert_eq!(
            i.of("https://a.test/here#top"),
            vec![("Work/Here", true), ("Other", false)]
        );
        assert!(i.of("https://c.test/").is_empty());
        assert_eq!(i.search("A.test", 9), vec!["Other", "Work/Here"]);
        assert_eq!(i.search("test HERE", 9), vec!["Elsewhere", "Work/Here"]);
        assert_eq!(i.search("work", 9), vec!["Work/Here"]);
        assert!(i.search("  ", 9).is_empty() && i.search("no page", 9).is_empty());
    }
}
