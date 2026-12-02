//! Offline pages for `https://<x>.test/` used by the conformance suite and
//! (later) agent evals. Only registered when
//! [`crate::CefEngineConfig::serve_test_hosts`] is set; never in normal
//! browsing.

use std::sync::{Arc, Mutex};

use cef::*;

/// Hosts served locally.
pub const TEST_HOSTS: &[&str] = &[
    "a.test", "b.test", "c.test", "d.test", "ads.test", "cdn.test",
];

/// Register the handler factory on a profile's request context.
pub fn register(context: &RequestContext) {
    for host in TEST_HOSTS {
        let mut factory = TestHostFactory::new();
        context.register_scheme_handler_factory(
            Some(&CefString::from("https")),
            Some(&CefString::from(*host)),
            Some(&mut factory),
        );
    }
}

fn page_for(url: &str) -> Vec<u8> {
    let host = url
        .split_once("://")
        .map(|(_, rest)| rest.split('/').next().unwrap_or(rest))
        .unwrap_or(url);
    format!(
        "<!doctype html><html><head><meta charset=utf-8><title>{host}</title></head>\
         <body><h1>{host}</h1><p>dsurf offline test page.</p>\
         <a id=next href=\"https://d.test/\">next</a> <a id=pop target=_blank href=\"https://c.test/popup\">pop</a>\
         <img src=\"https://ads.test/banner.png\"><img src=\"https://cdn.test/logo.png\">\
         <div class=ad-banner id=ad>AD</div><input id=q>\
         <script src=\"https://ads.test/track.js\"></script>\
         <script>window.__early = window.__dsurf_fake || 'late';</script></body></html>"
    )
    .into_bytes()
}

wrap_scheme_handler_factory! {
    struct TestHostFactory;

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
            let download = url.ends_with("/dl.txt");
            let body = if download { b"hello from dsurf".to_vec() } else { page_for(&url) };
            Some(TestPage::new(Arc::new(body), Arc::new(Mutex::new(0)), download))
        }
    }
}

wrap_resource_handler! {
    struct TestPage {
        body: Arc<Vec<u8>>,
        offset: Arc<Mutex<usize>>,
        // download: serve as an attachment (download test).
        download: bool,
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
                response.set_status(200);
                if self.download {
                    response.set_mime_type(Some(&CefString::from("application/octet-stream")));
                    response.set_header_by_name(
                        Some(&CefString::from("Content-Disposition")),
                        Some(&CefString::from("attachment; filename=\"dsurf test.txt\"")),
                        1,
                    );
                } else {
                    response.set_mime_type(Some(&CefString::from("text/html")));
                }
                response.set_charset(Some(&CefString::from("utf-8")));
                response.set_header_by_name(
                    Some(&CefString::from("Cache-Control")),
                    Some(&CefString::from("no-store")),
                    1,
                );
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
