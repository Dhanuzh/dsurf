//! dsurf's own pages (sidebar, command bar, settings…), served from the
//! `dsurf` scheme: `https://dsurf.localhost/` on Windows, `dsurf://localhost/`
//! elsewhere. Every web view can load the scheme, so the handler checks who
//! asks: only dsurf's own views get files or the command endpoint.
//!
//! UI → browser: `fetch("/api?w=<window>&c=<json>")`, handed to
//! [`UiConfig::on_command`]. A command too long for an address (64 KB) is
//! sent as the request's body instead of `c`. Browser → UI: `WebEngine::ui_execute`.

use std::sync::Arc;

use dsurf_engine::WindowId;

/// Scheme name of dsurf's pages.
pub const SCHEME: &str = "dsurf";

/// Files of the UI pages: path (without leading `/`) → (bytes, MIME type).
pub type UiFiles = Arc<dyn Fn(&str) -> Option<(Vec<u8>, &'static str)> + Send + Sync>;

/// Command callback: (window, JSON command). Post to the UI thread before
/// touching the engine.
pub type UiCommand = Arc<dyn Fn(WindowId, String) + Send + Sync>;

/// Configuration for dsurf's own pages.
#[derive(Clone)]
pub struct UiConfig {
    pub files: UiFiles,
    pub on_command: UiCommand,
    /// Sidebar width in DIP.
    pub width: i32,
}

impl std::fmt::Debug for UiConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UiConfig")
            .field("width", &self.width)
            .finish_non_exhaustive()
    }
}

/// Origin of dsurf's pages, without a trailing slash.
pub fn ui_origin() -> &'static str {
    if cfg!(windows) {
        "https://dsurf.localhost"
    } else {
        "dsurf://localhost"
    }
}

/// URL of `page` (e.g. `index.html`) for `window`.
pub fn ui_url(window: WindowId, page: &str) -> String {
    let sep = if page.contains('?') { '&' } else { '?' };
    format!("{}/{page}{sep}w={}", ui_origin(), window.0)
}

/// Whether `url` is one of dsurf's pages.
pub fn is_ui_url(url: &str) -> bool {
    url.starts_with(ui_origin()) && url[ui_origin().len()..].starts_with('/')
}

/// Value of query parameter `key` in `url`, percent-decoded.
pub fn query_param(url: &str, key: &str) -> Option<String> {
    let query = url.split_once('?')?.1.split('#').next()?;
    query.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        (k == key).then(|| percent_decode(v))
    })
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
                match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                    Some(b) => {
                        out.push(b);
                        i += 2;
                    }
                    None => out.push(b'%'),
                }
            }
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn path_of(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let path = rest.split_once('/').map_or("", |(_, p)| p);
    path.split(['?', '#']).next().unwrap_or("")
}

/// Answer a request on the dsurf scheme. `trusted`: the asking view is one
/// of dsurf's own. `sent`: the request's body.
pub fn respond(
    ui: Option<&UiConfig>,
    url: &str,
    sent: &[u8],
    trusted: bool,
) -> (u16, Vec<u8>, &'static str) {
    let Some(ui) = ui.filter(|_| trusted) else {
        return (403, b"forbidden".to_vec(), "text/plain");
    };
    let path = path_of(url);
    if path == "api" {
        let window = query_param(url, "w")
            .and_then(|w| w.parse().ok())
            .map(WindowId);
        let long = || {
            let s = std::str::from_utf8(sent).ok()?;
            (!s.is_empty()).then(|| s.to_owned())
        };
        return match (window, query_param(url, "c").or_else(long)) {
            (Some(window), Some(cmd)) => {
                (ui.on_command)(window, cmd);
                (200, b"{\"ok\":true}".to_vec(), "application/json")
            }
            _ => (400, b"{\"ok\":false}".to_vec(), "application/json"),
        };
    }
    let path = if path.is_empty() { "index.html" } else { path };
    match (ui.files)(path) {
        Some((body, mime)) => (200, body, mime),
        None => (404, b"not found".to_vec(), "text/plain"),
    }
}

/// Response headers for dsurf's pages.
pub const HEADERS: [(&str, &str); 3] = [
    ("Cache-Control", "no-store"),
    (
        "Content-Security-Policy",
        "default-src 'self'; img-src 'self' https: data:; style-src 'self' 'unsafe-inline'; script-src 'self' 'unsafe-inline'; connect-src 'self' ipc: http://ipc.localhost",
    ),
    ("X-Content-Type-Options", "nosniff"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn untrusted_views_get_nothing() {
        let ui = UiConfig {
            files: Arc::new(|_| Some((b"x".to_vec(), "text/plain"))),
            on_command: Arc::new(|_, _| panic!("no command from a web page")),
            width: 200,
        };
        let api = format!("{}/api?w=1&c=%7B%7D", ui_origin());
        assert_eq!(respond(Some(&ui), &api, b"{}", false).0, 403);
        assert_eq!(
            respond(
                Some(&ui),
                &format!("{}/index.html", ui_origin()),
                b"",
                false
            )
            .0,
            403
        );
        assert_eq!(
            respond(Some(&ui), &format!("{}/index.html", ui_origin()), b"", true).0,
            200
        );
        assert_eq!(
            query_param("x?c=%7B%22a%22%3A1%7D", "c").as_deref(),
            Some("{\"a\":1}")
        );
    }

    #[test]
    fn long_commands_come_in_the_body() {
        let got = Arc::new(std::sync::Mutex::new(Vec::new()));
        let g = got.clone();
        let ui = UiConfig {
            files: Arc::new(|_| None),
            on_command: Arc::new(move |w, c| g.lock().unwrap().push((w.0, c))),
            width: 200,
        };
        let url = format!("{}/api?w=3", ui_origin());
        let long = format!(
            "{{\"cmd\":\"note_save\",\"text\":\"{}\"}}",
            "é".repeat(100_000)
        );
        assert_eq!(respond(Some(&ui), &url, long.as_bytes(), true).0, 200);
        assert_eq!(respond(Some(&ui), &url, b"", true).0, 400);
        assert_eq!(respond(Some(&ui), &url, &[0xff, 0xfe], true).0, 400);
        assert_eq!(*got.lock().unwrap(), vec![(3, long)]);
    }
}
