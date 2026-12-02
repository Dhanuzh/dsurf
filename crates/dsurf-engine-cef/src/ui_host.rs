//! Host for dsurf's own UI (the Zen-style sidebar).
//!
//! The UI is an ordinary web page served from `https://dsurf.ui/` inside a
//! **separate in-memory request context**. Only that context has the
//! `dsurf.ui` handler, so web pages (which live in profile contexts) cannot
//! reach the UI's files or its command endpoint.
//!
//! UI → browser: `fetch("https://dsurf.ui/api?c=<json>")`; the command is
//! handed to [`UiConfig::on_command`] on Chromium's IO thread.
//! Browser → UI: [`crate::CefEngine::ui_execute`] runs JavaScript in the
//! UI page.

use std::sync::{Arc, Mutex};

use cef::*;
use dsurf_engine::WindowId;

/// Host name of the UI origin.
pub const UI_HOST: &str = "dsurf.ui";

/// Files of the UI page: path (without leading `/`) → (bytes, MIME type).
pub type UiFiles = Arc<dyn Fn(&str) -> Option<(Vec<u8>, &'static str)> + Send + Sync>;

/// Command callback: (window, JSON command). Runs on the IO thread; post to
/// the UI thread before touching the engine.
pub type UiCommand = Arc<dyn Fn(WindowId, String) + Send + Sync>;

/// Configuration for the per-window UI view.
#[derive(Clone)]
pub struct UiConfig {
    pub files: UiFiles,
    pub on_command: UiCommand,
    /// Sidebar width in DIP.
    pub width: i32,
}

/// URL of the UI page for `window`.
pub fn ui_url(window: WindowId) -> String {
    format!("https://{UI_HOST}/index.html?w={}", window.0)
}

/// Create the UI request context (in memory, no cookies on disk).
pub fn create_context(config: &UiConfig) -> Option<RequestContext> {
    let settings = RequestContextSettings::default();
    let context = request_context_create_context(Some(&settings), None)?;
    let mut factory = UiFactory::new(config.files.clone(), config.on_command.clone());
    context.register_scheme_handler_factory(
        Some(&CefString::from("https")),
        Some(&CefString::from(UI_HOST)),
        Some(&mut factory),
    );
    Some(context)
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

wrap_scheme_handler_factory! {
    struct UiFactory {
        files: UiFiles,
        on_command: UiCommand,
    }

    impl SchemeHandlerFactory {
        fn create(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _scheme_name: Option<&CefString>,
            request: Option<&mut Request>,
        ) -> Option<ResourceHandler> {
            let url = request
                .map(|r| CefString::from(&r.url()).to_string())
                .unwrap_or_default();
            let path = path_of(&url);
            let (status, body, mime) = if path == "api" {
                let window = query_param(&url, "w").and_then(|w| w.parse().ok()).map(WindowId);
                match (window, query_param(&url, "c")) {
                    (Some(window), Some(cmd)) => {
                        (self.on_command)(window, cmd);
                        (200, b"{\"ok\":true}".to_vec(), "application/json")
                    }
                    _ => (400, b"{\"ok\":false}".to_vec(), "application/json"),
                }
            } else {
                let path = if path.is_empty() { "index.html" } else { path };
                match (self.files)(path) {
                    Some((body, mime)) => (200, body, mime),
                    None => (404, b"not found".to_vec(), "text/plain"),
                }
            };
            Some(MemResource::new(status, Arc::new(body), mime, Arc::new(Mutex::new(0))))
        }
    }
}

wrap_resource_handler! {
    struct MemResource {
        status: i32,
        body: Arc<Vec<u8>>,
        mime: &'static str,
        offset: Arc<Mutex<usize>>,
    }

    impl ResourceHandler {
        fn open(
            &self,
            _request: Option<&mut Request>,
            handle_request: Option<&mut i32>,
            _callback: Option<&mut Callback>,
        ) -> i32 {
            if let Some(handle) = handle_request {
                *handle = 1;
            }
            1
        }

        fn response_headers(
            &self,
            response: Option<&mut Response>,
            response_length: Option<&mut i64>,
            _redirect_url: Option<&mut CefString>,
        ) {
            if let Some(response) = response {
                response.set_status(self.status);
                response.set_mime_type(Some(&CefString::from(self.mime)));
                response.set_charset(Some(&CefString::from("utf-8")));
                for (name, value) in [
                    ("Cache-Control", "no-store"),
                    (
                        "Content-Security-Policy",
                        "default-src 'self'; img-src 'self' https: data:; style-src 'self' 'unsafe-inline'; script-src 'self'",
                    ),
                    ("X-Content-Type-Options", "nosniff"),
                ] {
                    response.set_header_by_name(
                        Some(&CefString::from(name)),
                        Some(&CefString::from(value)),
                        1,
                    );
                }
            }
            if let Some(len) = response_length {
                *len = self.body.len() as i64;
            }
        }

        fn read(
            &self,
            data_out: *mut u8,
            bytes_to_read: i32,
            bytes_read: Option<&mut i32>,
            _callback: Option<&mut ResourceReadCallback>,
        ) -> i32 {
            let mut offset = self.offset.lock().expect("offset");
            let remaining = &self.body[*offset..];
            let n = remaining.len().min(usize::try_from(bytes_to_read).unwrap_or(0));
            if n > 0 && !data_out.is_null() {
                // SAFETY: CEF guarantees `data_out` points to at least
                // `bytes_to_read` writable bytes for the duration of this call.
                unsafe { std::ptr::copy_nonoverlapping(remaining.as_ptr(), data_out, n) };
            }
            *offset += n;
            if let Some(read) = bytes_read {
                *read = i32::try_from(n).unwrap_or(0);
            }
            i32::from(n > 0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_and_path_parsing() {
        let url = "https://dsurf.ui/api?w=12&c=%7B%22cmd%22%3A%22new%20tab%22%7D#x";
        assert_eq!(path_of(url), "api");
        assert_eq!(query_param(url, "w").as_deref(), Some("12"));
        assert_eq!(
            query_param(url, "c").as_deref(),
            Some("{\"cmd\":\"new tab\"}")
        );
        assert_eq!(query_param(url, "zz"), None);
        assert_eq!(path_of("https://dsurf.ui/"), "");
        assert_eq!(path_of("https://dsurf.ui/app.js?v=1"), "app.js");
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("%zz"), "%zz");
        assert_eq!(percent_decode("%e2%9c%93"), "✓");
    }
}
