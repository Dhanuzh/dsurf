//! Your own Tab searches: type a short word, press Tab, search that site.
//! The list is a setting (`site_searches`); this finds a site's search
//! address from a page of its results.

use url::Url;

use super::*;
use crate::prefs::SiteSearch;

/// Names sites give the words searched for, most telling first.
const WORDS: [&str; 24] = [
    "q",
    "query",
    "search_query",
    "searchquery",
    "search",
    "searchterm",
    "search_term",
    "searchtext",
    "searchstring",
    "keywords",
    "keyword",
    "term",
    "terms",
    "text",
    "field-keywords",
    "_nkw",
    "find",
    "find_desc",
    "wd",
    "kw",
    "s",
    "k",
    "p",
    "w",
];
/// Parts that belong to one visit, not to the search.
const DROP: [&str; 12] = [
    "page",
    "start",
    "offset",
    "from",
    "ref",
    "referrer",
    "source",
    "sessionid",
    "sid",
    "token",
    "gclid",
    "fbclid",
];

/// The search address behind a results page, with `{q}` for the words.
pub(super) fn template_of(page: &str) -> Option<String> {
    let u = Url::parse(page).ok()?;
    if !matches!(u.scheme(), "http" | "https") || !u.username().is_empty() || u.password().is_some()
    {
        return None;
    }
    let base = format!("{}{}", u.origin().ascii_serialization(), u.path());
    let enc = |s: &str| {
        url::form_urlencoded::byte_serialize(s.as_bytes())
            .collect::<String>()
            .replace('+', "%20")
    };
    let pairs: Vec<(String, String)> = u.query_pairs().into_owned().collect();
    let words = WORDS.iter().find_map(|w| {
        pairs
            .iter()
            .position(|(k, v)| k.to_lowercase() == *w && !v.trim().is_empty())
    });
    if let Some(i) = words {
        let query: Vec<String> = pairs
            .iter()
            .enumerate()
            .filter(|(n, (k, _))| {
                let k = k.to_lowercase();
                *n == i || !(k.starts_with("utm_") || DROP.contains(&k.as_str()))
            })
            .map(|(n, (k, v))| {
                if n == i {
                    format!("{}={{q}}", enc(k))
                } else {
                    format!("{}={}", enc(k), enc(v))
                }
            })
            .collect();
        return Some(format!("{base}?{}", query.join("&")));
    }
    // "/search/cats"
    let mut parts: Vec<&str> = u.path().split('/').collect();
    let at = parts
        .iter()
        .position(|p| matches!(p.to_lowercase().as_str(), "search" | "s" | "find"))?
        + 1;
    if parts.get(at).is_none_or(|p| p.is_empty()) {
        return None;
    }
    parts[at] = "{q}";
    parts.truncate(at + 1);
    Some(format!(
        "{}{}",
        u.origin().ascii_serialization(),
        parts.join("/")
    ))
}

/// A short word for `host`: its main name ("jira.example.com" → "jira").
fn word_for(host: &str, taken: &[SiteSearch]) -> String {
    let host = host.trim_start_matches("www.");
    let labels: Vec<&str> = host.split('.').collect();
    let main = match labels.len() {
        0 | 1 => host,
        2 => labels[0],
        // "docs.example.com" → docs, "en.example.org" → example
        _ if labels[0].len() > 2 => labels[0],
        _ => labels[1],
    };
    let main: String = main
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '-')
        .take(20)
        .collect();
    let free = |w: &str| !taken.iter().any(|s| s.key == w);
    if free(&main) {
        return main;
    }
    (2..)
        .map(|n| format!("{main}{n}"))
        .find(|w| free(w))
        .unwrap_or(main)
}

impl Browser {
    /// "Add Tab search for this site"; `None` = another command.
    pub(super) fn run_site_search(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        cmd: &str,
        tab: Option<TabId>,
    ) -> Option<bool> {
        if cmd != "site_search_add" {
            return None;
        }
        let url = tab
            .and_then(|t| engine.tab_state(t).ok())
            .map(|s| s.current().url.clone())
            .unwrap_or_default();
        let (Some(found), Some(host)) = (template_of(&url), omnibox::host_of(&url)) else {
            self.toast(
                engine,
                window,
                "Search for a word on this site first, then run this on the page with the results",
            );
            return Some(false);
        };
        let mut list = crate::prefs::with(|p| p.site_searches.clone());
        let (text, key) = if let Some(s) = list.iter().find(|s| s.url == found) {
            ("is already set up", s.key.clone())
        } else {
            let key = word_for(host, &list);
            list.push(SiteSearch {
                name: host.trim_start_matches("www.").to_owned(),
                key: key.clone(),
                url: found,
            });
            let saved = crate::prefs::update(|p| p.patch(&json!({ "site_searches": list })))
                .is_ok()
                && crate::prefs::with(|p| p.site_searches.iter().any(|s| s.key == key));
            if !saved {
                self.toast(engine, window, "This search could not be saved");
                return Some(false);
            }
            ("is ready", key)
        };
        let ids: Vec<WindowId> = self.windows.keys().copied().collect();
        self.dirty.extend(ids);
        self.refresh_settings(engine);
        let t = Value::String(format!("Tab search {text}: type “{key}”, then Tab"));
        let a = json!({"label": "Change", "cmd": "open_settings", "args": {"pane": "search"}});
        engine.ui_execute(window, &format!("window.dsurf && dsurf.toast({t}, {a})"));
        Some(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_search_address_of_a_results_page() {
        let t = |u: &str| template_of(u).unwrap_or_default();
        assert_eq!(
            t("https://docs.test/find?lang=en&q=two+words&page=3&utm_source=x"),
            "https://docs.test/find?lang=en&q={q}"
        );
        assert_eq!(
            t("https://shop.test/s?k=red%20shoes&ref=nb_sb"),
            "https://shop.test/s?k={q}"
        );
        assert_eq!(
            t("https://a.test/search/cats/2"),
            "https://a.test/search/{q}"
        );
        // The telling name wins over a short one.
        assert_eq!(
            t("http://a.test:8080/?s=1&query=x"),
            "http://a.test:8080/?s=1&query={q}"
        );
        for no in [
            "https://a.test/",
            "https://a.test/search/",
            "https://a.test/?q=",
            "https://u:p@a.test/?q=x",
            "file:///c:/x?q=1",
            "javascript:alert(1)?q=1",
        ] {
            assert_eq!(t(no), "", "{no}");
        }
    }

    #[test]
    fn a_short_word_that_is_free() {
        let s = |k: &str| SiteSearch {
            name: k.into(),
            key: k.into(),
            url: "https://a.test/?q={q}".into(),
        };
        assert_eq!(word_for("www.example.com", &[]), "example");
        assert_eq!(word_for("jira.corp.example.com", &[]), "jira");
        assert_eq!(word_for("en.wiki.test", &[]), "wiki");
        assert_eq!(word_for("localhost", &[]), "localhost");
        assert_eq!(word_for("jira.x.test", &[s("jira"), s("jira2")]), "jira3");
    }
}
