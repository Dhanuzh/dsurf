//! Address field input → URL, and the browser keymap.

/// Search engine used for non-URL input. `{q}` is replaced by the
/// percent-encoded query.
pub const DEFAULT_SEARCH: &str = "https://duckduckgo.com/?q={q}";

/// Search shortcuts ("!bangs"): `!yt cats` or `cats !yt`. A bang alone
/// opens the site. (trigger, search URL with `{q}`, home page).
pub const BANGS: &[(&str, &str, &str)] = &[
    (
        "g",
        "https://www.google.com/search?q={q}",
        "https://www.google.com/",
    ),
    (
        "gi",
        "https://www.google.com/search?tbm=isch&q={q}",
        "https://images.google.com/",
    ),
    (
        "gm",
        "https://www.google.com/maps/search/{q}",
        "https://www.google.com/maps",
    ),
    (
        "maps",
        "https://www.google.com/maps/search/{q}",
        "https://www.google.com/maps",
    ),
    (
        "ddg",
        "https://duckduckgo.com/?q={q}",
        "https://duckduckgo.com/",
    ),
    (
        "b",
        "https://www.bing.com/search?q={q}",
        "https://www.bing.com/",
    ),
    ("k", "https://kagi.com/search?q={q}", "https://kagi.com/"),
    (
        "yt",
        "https://www.youtube.com/results?search_query={q}",
        "https://www.youtube.com/",
    ),
    (
        "w",
        "https://en.wikipedia.org/w/index.php?search={q}",
        "https://en.wikipedia.org/",
    ),
    (
        "wiki",
        "https://en.wikipedia.org/w/index.php?search={q}",
        "https://en.wikipedia.org/",
    ),
    (
        "gh",
        "https://github.com/search?q={q}",
        "https://github.com/",
    ),
    (
        "so",
        "https://stackoverflow.com/search?q={q}",
        "https://stackoverflow.com/",
    ),
    (
        "r",
        "https://www.reddit.com/search/?q={q}",
        "https://www.reddit.com/",
    ),
    (
        "hn",
        "https://hn.algolia.com/?q={q}",
        "https://news.ycombinator.com/",
    ),
    (
        "a",
        "https://www.amazon.com/s?k={q}",
        "https://www.amazon.com/",
    ),
    ("x", "https://x.com/search?q={q}", "https://x.com/"),
    (
        "imdb",
        "https://www.imdb.com/find/?q={q}",
        "https://www.imdb.com/",
    ),
    (
        "wa",
        "https://www.wolframalpha.com/input?i={q}",
        "https://www.wolframalpha.com/",
    ),
    (
        "tr",
        "https://translate.google.com/?sl=auto&tl=en&text={q}",
        "https://translate.google.com/",
    ),
    (
        "mdn",
        "https://developer.mozilla.org/en-US/search?q={q}",
        "https://developer.mozilla.org/",
    ),
    (
        "npm",
        "https://www.npmjs.com/search?q={q}",
        "https://www.npmjs.com/",
    ),
    (
        "crates",
        "https://crates.io/search?q={q}",
        "https://crates.io/",
    ),
    (
        "docs",
        "https://docs.rs/releases/search?query={q}",
        "https://docs.rs/",
    ),
    (
        "rs",
        "https://doc.rust-lang.org/std/?search={q}",
        "https://doc.rust-lang.org/std/",
    ),
    (
        "py",
        "https://docs.python.org/3/search.html?q={q}",
        "https://docs.python.org/3/",
    ),
    (
        "pypi",
        "https://pypi.org/search/?q={q}",
        "https://pypi.org/",
    ),
    ("chat", "https://chatgpt.com/?q={q}", "https://chatgpt.com/"),
    (
        "claude",
        "https://claude.ai/new?q={q}",
        "https://claude.ai/new",
    ),
    (
        "p",
        "https://www.perplexity.ai/search?q={q}",
        "https://www.perplexity.ai/",
    ),
    ("doc", "https://docs.new/", "https://docs.new/"),
    ("sheet", "https://sheets.new/", "https://sheets.new/"),
    ("slides", "https://slides.new/", "https://slides.new/"),
    ("meet", "https://meet.new/", "https://meet.new/"),
    ("cal", "https://cal.new/", "https://cal.new/"),
];

/// `!yt cats`, `cats !yt` → the site's search; `!yt` → its home page.
pub fn resolve_bang(text: &str) -> Option<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let (i, bang) = words
        .iter()
        .enumerate()
        .filter(|(i, _)| *i == 0 || *i == words.len() - 1)
        .find_map(|(i, w)| {
            let trigger = w.strip_prefix('!')?.to_ascii_lowercase();
            BANGS.iter().find(|(t, _, _)| *t == trigger).map(|b| (i, b))
        })?;
    let rest: Vec<&str> = words
        .iter()
        .enumerate()
        .filter(|(j, _)| *j != i)
        .map(|(_, w)| *w)
        .collect();
    let q = rest.join(" ");
    Some(if q.is_empty() {
        bang.2.to_owned()
    } else {
        bang.1.replace("{q}", &encode_query(&q))
    })
}

/// Turn what the user typed into a URL to load. Never yields `javascript:`
/// (typed scripts are a classic self-XSS vector); `None` means "ignore".
///
/// - `https://x`, `http://x`, `file:`, `about:` → as is
/// - `example.com`, `localhost:8080/a`, `10.0.0.1` → `https://…`
///   (`http://` for localhost and IP literals)
/// - anything else → search
pub fn resolve_input(input: &str, search: &str) -> Option<String> {
    let text = input.trim();
    if text.is_empty() {
        return None;
    }
    if text.contains('!')
        && let Some(url) = resolve_bang(text)
    {
        return Some(url);
    }
    let lower = text.to_ascii_lowercase();
    if lower.starts_with("javascript:") || lower.starts_with("data:") {
        return None;
    }
    if let Some((scheme, _)) = lower.split_once("://")
        && matches!(scheme, "http" | "https" | "file" | "chrome" | "devtools")
    {
        return Some(text.to_owned());
    }
    if lower.starts_with("about:") || lower.starts_with("view-source:") {
        return Some(text.to_owned());
    }
    if !text.contains(char::is_whitespace) && looks_like_host(&lower) {
        let host = lower.split(['/', '?', '#']).next().unwrap_or("");
        let bare = host.rsplit_once(':').map_or(host, |(h, _)| h);
        let scheme = if bare == "localhost" || is_ip(bare) {
            "http"
        } else {
            "https"
        };
        return Some(format!("{scheme}://{text}"));
    }
    Some(search.replace("{q}", &encode_query(text)))
}

fn is_ip(host: &str) -> bool {
    host.parse::<std::net::Ipv4Addr>().is_ok()
        || host
            .trim_start_matches('[')
            .trim_end_matches(']')
            .parse::<std::net::Ipv6Addr>()
            .is_ok()
}

fn looks_like_host(lower: &str) -> bool {
    let host = lower.split(['/', '?', '#']).next().unwrap_or("");
    let (bare, port) = match host.rsplit_once(':') {
        Some((h, p)) if !h.contains(':') => (h, Some(p)),
        _ => (host, None),
    };
    if port.is_some_and(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit())) {
        return false;
    }
    if bare == "localhost" || is_ip(bare) {
        return true;
    }
    let labels: Vec<&str> = bare.split('.').collect();
    labels.len() >= 2
        && labels.iter().all(|l| {
            !l.is_empty()
                && !l.starts_with('-')
                && l.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b >= 0x80)
        })
        && labels
            .last()
            .is_some_and(|tld| tld.len() >= 2 && !tld.bytes().all(|b| b.is_ascii_digit()))
}

/// Search URL for `q` with a `{q}` template (never treated as an address).
pub fn search_url(template: &str, q: &str) -> String {
    let q = q.split_whitespace().collect::<Vec<_>>().join(" ");
    template.replace("{q}", &encode_query(&q))
}

/// Link to `url` that scrolls to and highlights `selection` (a text
/// fragment, `#:~:text=`). Long selections use the first and last words.
pub fn text_fragment_link(url: &str, selection: &str) -> String {
    fn enc(s: &str) -> String {
        let mut out = String::new();
        for b in s.bytes() {
            match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' | b'~' => out.push(b as char),
                _ => out.push_str(&format!("%{b:02X}")),
            }
        }
        out
    }
    let base = url.split('#').next().unwrap_or(url);
    let words: Vec<&str> = selection.split_whitespace().collect();
    let directive = if words.len() <= 8 {
        enc(&words.join(" "))
    } else {
        format!(
            "{},{}",
            enc(&words[..4].join(" ")),
            enc(&words[words.len() - 4..].join(" "))
        )
    };
    format!("{base}#:~:text={directive}")
}

fn encode_query(q: &str) -> String {
    let mut out = String::new();
    for b in q.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Host of a URL (`None` for non-network URLs).
pub fn host_of(url: &str) -> Option<&str> {
    let (scheme, rest) = url.split_once("://")?;
    if !matches!(scheme, "http" | "https") {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let host = if host.starts_with('[') {
        host.split_once(']').map_or(host, |(h, _)| &h[1..])
    } else {
        host.split(':').next().unwrap_or(host)
    };
    (!host.is_empty()).then_some(host)
}

/// Modifier state of a key press.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub meta: bool,
}

/// Browser shortcuts. `key` is a Windows virtual key code (web views report
/// these on every platform). Returns the shell command name.
pub fn accelerator(key: i32, m: Mods) -> Option<&'static str> {
    // Cmd on macOS plays the role of Ctrl elsewhere.
    let ctrl = m.ctrl || m.meta;
    Some(match (ctrl, m.shift, m.alt, key) {
        (true, false, false, 0x54) => "new_tab",          // Ctrl+T
        (true, true, false, 0x54) => "reopen_closed_tab", // Ctrl+Shift+T
        (true, false, false, 0x57) | (true, false, false, 0x73) => "close_tab", // Ctrl+W, Ctrl+F4
        (true, false, false, 0x4C) | (false, false, true, 0x44) => "focus_address", // Ctrl+L, Alt+D
        (false, false, false, 0x75) => "focus_address",   // F6
        (true, false, false, 0x4B) => "palette",          // Ctrl+K
        (true, false, false, 0x09) | (true, false, false, 0x22) => "next_tab", // Ctrl+Tab, Ctrl+PgDn
        (true, true, false, 0x09) | (true, false, false, 0x21) => "prev_tab", // Ctrl+Shift+Tab, Ctrl+PgUp
        (true, false, false, k @ 0x31..=0x38) => match k - 0x31 {
            0 => "tab_1",
            1 => "tab_2",
            2 => "tab_3",
            3 => "tab_4",
            4 => "tab_5",
            5 => "tab_6",
            6 => "tab_7",
            _ => "tab_8",
        },
        (true, false, false, 0x39) => "tab_last", // Ctrl+9
        (true, false, false, 0x52) | (false, false, false, 0x74) => "reload", // Ctrl+R, F5
        (true, true, false, 0x52) | (true, false, false, 0x74) => "hard_reload", // Ctrl+Shift+R, Ctrl+F5
        (false, false, true, 0x25) => "back",                                    // Alt+Left
        (false, false, true, 0x27) => "forward",                                 // Alt+Right
        // Zen: Ctrl+S compact mode (Ctrl+Alt+C kept as before).
        (true, false, false, 0x53) | (true, false, true, 0x43) => "toggle_compact",
        (true, true, false, 0x53) => "toggle_split", // Ctrl+Shift+S
        (true, false, true, 0x27) => "next_workspace", // Ctrl+Alt+Right
        (true, false, true, 0x25) => "prev_workspace", // Ctrl+Alt+Left
        (true, false, false, 0x46) => "find",        // Ctrl+F
        (true, false, false, 0xBB) | (true, true, false, 0xBB) => "zoom_in", // Ctrl+=
        (true, false, false, 0xBD) => "zoom_out",    // Ctrl+-
        (true, false, false, 0x30) => "zoom_reset",  // Ctrl+0
        (false, false, false, 0x7B) | (true, true, false, 0x49) => "devtools", // F12, Ctrl+Shift+I
        (true, true, false, 0x44) => "toggle_pin",   // Ctrl+Shift+D (Zen)
        (true, false, false, 0x44) => "bookmark_toggle", // Ctrl+D
        (true, true, false, 0x45) => "toggle_agent", // Ctrl+Shift+E
        (true, false, false, 0x4E) | (true, true, false, 0x4E) => "new_window", // Ctrl+N, Ctrl+Shift+N
        (true, true, false, 0x50) => "new_private_window",                      // Ctrl+Shift+P
        // Zen: Alt+1…Alt+0 switch to space 1…10.
        (false, false, true, k @ 0x30..=0x39) => match k {
            0x31 => "workspace_1",
            0x32 => "workspace_2",
            0x33 => "workspace_3",
            0x34 => "workspace_4",
            0x35 => "workspace_5",
            0x36 => "workspace_6",
            0x37 => "workspace_7",
            0x38 => "workspace_8",
            0x39 => "workspace_9",
            _ => "workspace_10",
        },
        (true, false, true, 0x53) => "toggle_peek", // Ctrl+Alt+S
        (true, false, false, 0xBF) => "shortcut_sheet", // Ctrl+/
        (true, true, false, 0xDD) => "pip",         // Ctrl+Shift+] (as Firefox)
        (true, true, false, 0x4D) => "device_preview", // Ctrl+Shift+M (as Chrome)
        (true, true, false, 0x4B) => "close_unpinned", // Ctrl+Shift+K
        (true, false, true, 0x47) => "split_layout_grid", // Ctrl+Alt+G
        (true, false, true, 0x56) => "split_layout_vertical", // Ctrl+Alt+V
        (true, false, true, 0x48) => "split_layout_horizontal", // Ctrl+Alt+H
        (true, false, true, 0x55) => "unsplit",     // Ctrl+Alt+U
        (false, true, true, 0x4C) | (true, true, false, 0x4F) => "open_library", // Alt+Shift+L, Ctrl+Shift+O
        (true, false, false, 0x4F) => "glance_expand",                           // Ctrl+O
        (false, false, true, 0x4C) => "little_window",                           // Alt+L
        (true, true, false, 0x42) => "toggle_bookmarks_bar",                     // Ctrl+Shift+B
        (true, false, true, 0x42) => "boost_site",                               // Ctrl+Alt+B
        (true, false, false, 0x4A) => "open_downloads",                          // Ctrl+J
        (true, true, false, 0x43) => "copy_url",                                 // Ctrl+Shift+C
        (false, false, false, 0x71) => "rename_tab",                             // F2
        (true, false, false, 0x48) => "show_history", // Ctrl+H                            // Ctrl+N
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(s: &str) -> Option<String> {
        resolve_input(s, DEFAULT_SEARCH)
    }

    #[test]
    fn text_fragments() {
        assert_eq!(
            text_fragment_link("https://a.test/p#top", "hello,  world-wide"),
            "https://a.test/p#:~:text=hello%2C%20world%2Dwide"
        );
        assert_eq!(
            text_fragment_link(
                "https://a.test/",
                "one two three four five six seven eight nine ten"
            ),
            "https://a.test/#:~:text=one%20two%20three%20four,seven%20eight%20nine%20ten"
        );
        assert_eq!(
            search_url(DEFAULT_SEARCH, " rust.rs & co "),
            "https://duckduckgo.com/?q=rust.rs+%26+co"
        );
    }

    #[test]
    fn bangs() {
        assert_eq!(
            r("!yt lo fi").as_deref(),
            Some("https://www.youtube.com/results?search_query=lo+fi")
        );
        assert_eq!(
            r("serde derive !docs").as_deref(),
            Some("https://docs.rs/releases/search?query=serde+derive")
        );
        assert_eq!(r("!GH").as_deref(), Some("https://github.com/"));
        assert_eq!(r("!doc").as_deref(), Some("https://docs.new/"));
        // Not a known bang, or in the middle: an ordinary search.
        assert!(r("!nope x").unwrap().contains("nope"));
        assert!(r("a !yt b").unwrap().starts_with("https://duckduckgo.com/"));
    }

    #[test]
    fn urls_and_hosts() {
        assert_eq!(r("https://a.b/c").as_deref(), Some("https://a.b/c"));
        assert_eq!(r(" example.com ").as_deref(), Some("https://example.com"));
        assert_eq!(
            r("example.com/path?q=1").as_deref(),
            Some("https://example.com/path?q=1")
        );
        assert_eq!(
            r("localhost:8080/x").as_deref(),
            Some("http://localhost:8080/x")
        );
        assert_eq!(r("192.168.1.1").as_deref(), Some("http://192.168.1.1"));
        assert_eq!(r("about:blank").as_deref(), Some("about:blank"));
        assert_eq!(r("bücher.de").as_deref(), Some("https://bücher.de"));
    }

    #[test]
    fn searches() {
        assert_eq!(
            r("rust borrow checker").as_deref(),
            Some("https://duckduckgo.com/?q=rust+borrow+checker")
        );
        assert_eq!(
            r("c++").as_deref(),
            Some("https://duckduckgo.com/?q=c%2B%2B")
        );
        assert_eq!(r("1.5").as_deref(), Some("https://duckduckgo.com/?q=1.5"));
        assert_eq!(r("word").as_deref(), Some("https://duckduckgo.com/?q=word"));
        assert_eq!(
            r("a.b c").as_deref(),
            Some("https://duckduckgo.com/?q=a.b+c")
        );
        assert_eq!(
            r("host:abc").as_deref(),
            Some("https://duckduckgo.com/?q=host%3Aabc")
        );
    }

    #[test]
    fn scripts_are_refused() {
        assert_eq!(r("javascript:alert(1)"), None);
        assert_eq!(r("JavaScript:alert(1)"), None);
        assert_eq!(r("data:text/html,x"), None);
        assert_eq!(r("   "), None);
    }

    #[test]
    fn hosts() {
        assert_eq!(
            host_of("https://www.example.com/a"),
            Some("www.example.com")
        );
        assert_eq!(host_of("http://u:p@h.test:81/"), Some("h.test"));
        assert_eq!(host_of("http://[::1]:80/"), Some("::1"));
        assert_eq!(host_of("about:blank"), None);
        assert_eq!(host_of("file:///x"), None);
    }

    #[test]
    fn keymap() {
        let ctrl = Mods {
            ctrl: true,
            ..Default::default()
        };
        let ctrl_shift = Mods {
            ctrl: true,
            shift: true,
            ..Default::default()
        };
        assert_eq!(accelerator(0x54, ctrl), Some("new_tab"));
        assert_eq!(accelerator(0x54, ctrl_shift), Some("reopen_closed_tab"));
        assert_eq!(accelerator(0x33, ctrl), Some("tab_3"));
        assert_eq!(accelerator(0x43, ctrl_shift), Some("copy_url"));
        assert_eq!(accelerator(0x71, Mods::default()), Some("rename_tab"));
        assert_eq!(accelerator(0x48, ctrl), Some("show_history"));
        // Zen's keymap.
        let alt = Mods {
            alt: true,
            ..Mods::default()
        };
        let ctrl_alt = Mods {
            ctrl: true,
            alt: true,
            ..Mods::default()
        };
        assert_eq!(accelerator(0x53, ctrl), Some("toggle_compact"));
        assert_eq!(accelerator(0x44, ctrl_shift), Some("toggle_pin"));
        assert_eq!(accelerator(0x44, ctrl), Some("bookmark_toggle"));
        assert_eq!(accelerator(0x31, alt), Some("workspace_1"));
        assert_eq!(accelerator(0x30, alt), Some("workspace_10"));
        assert_eq!(accelerator(0x47, ctrl_alt), Some("split_layout_grid"));
        assert_eq!(accelerator(0x4B, ctrl_shift), Some("close_unpinned"));
        assert_eq!(accelerator(0x09, ctrl_shift), Some("prev_tab"));
        assert_eq!(accelerator(0x54, Mods::default()), None, "plain T types");
        assert_eq!(
            accelerator(
                0x54,
                Mods {
                    meta: true,
                    ..Default::default()
                }
            ),
            Some("new_tab")
        );
    }
}
