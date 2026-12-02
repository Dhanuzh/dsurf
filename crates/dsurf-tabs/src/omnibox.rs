//! Address field input → URL, and the browser keymap.

/// Search engine used for non-URL input. `{q}` is replaced by the
/// percent-encoded query.
pub const DEFAULT_SEARCH: &str = "https://duckduckgo.com/?q={q}";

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

/// Browser shortcuts. `key` is a Windows virtual key code (CEF reports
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
        (true, false, true, 0x43) => "toggle_compact",                           // Ctrl+Alt+C
        (true, true, false, 0x53) => "toggle_split",                             // Ctrl+Shift+S
        (true, false, true, 0x27) => "next_workspace",                           // Ctrl+Alt+Right
        (true, false, true, 0x25) => "prev_workspace",                           // Ctrl+Alt+Left
        (true, false, false, 0x46) => "find",                                    // Ctrl+F
        (true, false, false, 0xBB) | (true, true, false, 0xBB) => "zoom_in",     // Ctrl+=
        (true, false, false, 0xBD) => "zoom_out",                                // Ctrl+-
        (true, false, false, 0x30) => "zoom_reset",                              // Ctrl+0
        (false, false, false, 0x7B) | (true, true, false, 0x49) => "devtools", // F12, Ctrl+Shift+I
        (true, false, false, 0x44) => "toggle_pin",                            // Ctrl+D
        (true, true, false, 0x45) => "toggle_agent",                           // Ctrl+Shift+E
        (true, false, false, 0x4E) => "new_window",
        (true, true, false, 0x43) => "copy_url", // Ctrl+Shift+C
        (false, false, false, 0x71) => "rename_tab", // F2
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
