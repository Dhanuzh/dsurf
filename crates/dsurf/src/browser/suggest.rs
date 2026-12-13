//! Search suggestions while typing ("rainbow colors", "rainbow meaning"…),
//! from the search engine the user picked, like other browsers. Off with
//! Settings › Search › suggestions, and never in private windows. Engines
//! without a public suggestion service (Kagi, Startpage, Perplexity,
//! custom) get none: typing is never sent to a provider not chosen.

use serde_json::Value;

use super::{Browser, WebEngine, WindowId};
use crate::agent_host::Op;

/// Most suggestions shown.
const MAX: usize = 6;

/// The suggestion service of search engine `id` for query `q`.
pub(super) fn endpoint(id: &str, q: &str) -> Option<String> {
    let q = url::form_urlencoded::byte_serialize(q.as_bytes()).collect::<String>();
    Some(match id {
        "google" => {
            format!("https://suggestqueries.google.com/complete/search?client=firefox&q={q}")
        }
        "bing" => format!("https://api.bing.com/osjson.aspx?query={q}"),
        "duckduckgo" => format!("https://duckduckgo.com/ac/?q={q}&type=list"),
        "brave" => format!("https://search.brave.com/api/suggest?q={q}"),
        "ecosia" => format!("https://ac.ecosia.org/autocomplete?q={q}&type=list"),
        _ => return None,
    })
}

/// Suggestions from an OpenSearch answer: `["q", ["s1", "s2", …], …]`.
pub(super) fn parse(body: &str, q: &str) -> Vec<String> {
    let Ok(v) = serde_json::from_str::<Value>(body) else {
        return Vec::new();
    };
    let ql = q.trim().to_lowercase();
    v.get(1)
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty() && s.to_lowercase() != ql && s.len() <= 200)
                .take(MAX)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

fn fetch(url: &str, q: &str) -> Vec<String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(3)))
        .user_agent("Mozilla/5.0 dsurf")
        .build()
        .into();
    agent
        .get(url)
        .call()
        .ok()
        .and_then(|mut r| {
            r.body_mut()
                .with_config()
                .limit(256 * 1024)
                .read_to_string()
                .ok()
        })
        .map(|b| parse(&b, q))
        .unwrap_or_default()
}

/// Looks like an address rather than words to search.
fn looks_like_url(q: &str) -> bool {
    q.contains("://") || (!q.contains(' ') && q.contains('.') && !q.ends_with('.'))
}

impl Browser {
    /// Ask the search engine for suggestions for `q` (worker thread); the
    /// answer goes to the Start page (`float == false`) or the command bar.
    pub(super) fn web_suggest(&self, window: WindowId, q: &str, float: bool) {
        let q = q.trim();
        if q.is_empty()
            || q.len() > 120
            || looks_like_url(q)
            || self.private_windows.contains(&window)
            || !crate::prefs::with(|p| p.search_suggestions)
        {
            return;
        }
        let Some(url) = endpoint(&crate::prefs::with(|p| p.search_engine.clone()), q) else {
            return;
        };
        let q = q.to_owned();
        let _ = std::thread::Builder::new()
            .name("dsurf-suggest".into())
            .spawn(move || {
                let list = fetch(&url, &q);
                if !list.is_empty() {
                    crate::agent_host::post(Op::WebSuggest {
                        window,
                        q,
                        list,
                        float,
                    });
                }
            });
    }

    pub(super) fn on_web_suggest(
        &self,
        engine: &WebEngine,
        window: WindowId,
        q: &str,
        list: Vec<String>,
        float: bool,
    ) {
        let js = format!(
            "window.dsurf && dsurf.webSuggest && dsurf.webSuggest({}, {})",
            Value::String(q.to_owned()),
            Value::from(list)
        );
        if float {
            engine.float_execute(window, &js);
        } else {
            engine.dock_execute(window, &js);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opensearch_answers() {
        let body = r#"["rain",["rain","rainbow","rain radar","",  "rain sounds"],[],{}]"#;
        assert_eq!(
            parse(body, "rain"),
            ["rainbow", "rain radar", "rain sounds"]
        );
        assert!(parse("not json", "x").is_empty());
        assert!(parse(r#"{"a":1}"#, "x").is_empty());
    }

    #[test]
    fn engines_and_addresses() {
        assert!(endpoint("google", "a b").unwrap().ends_with("q=a+b"));
        assert!(endpoint("kagi", "x").is_none());
        assert!(endpoint("custom", "x").is_none());
        assert!(looks_like_url("example.com"));
        assert!(looks_like_url("https://x"));
        assert!(!looks_like_url("rain in spain"));
    }

    /// `cargo test -- --ignored suggest_live`
    #[test]
    #[ignore = "network"]
    fn suggest_live() {
        for id in ["google", "bing", "duckduckgo", "brave", "ecosia"] {
            let got = fetch(&endpoint(id, "rainbow").unwrap(), "rainbow");
            assert!(!got.is_empty(), "{id} gave no suggestions");
        }
    }
}
