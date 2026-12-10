//! Offline pages for `https://<x>.test/` used by the conformance suite and
//! the selftest. Served only when `EngineConfig::serve_test_hosts` is set;
//! never in normal browsing.

/// Hosts served locally.
pub const TEST_HOSTS: &[&str] = &[
    "a.test", "b.test", "c.test", "d.test", "ads.test", "cdn.test", "dl.test",
];

/// Whether `url` is on a test host.
pub fn is_test_url(url: &str) -> bool {
    let host = url
        .split_once("://")
        .map(|(_, rest)| rest.split(['/', '?', '#']).next().unwrap_or(rest))
        .unwrap_or("");
    TEST_HOSTS.contains(&host)
}

/// A served test response: body, MIME type, and `Content-Disposition`.
#[derive(Debug)]
pub struct TestResponse {
    pub body: Vec<u8>,
    pub mime: &'static str,
    pub disposition: Option<&'static str>,
}

/// The response for a test-host `url`.
pub fn respond(url: &str) -> TestResponse {
    if url.ends_with("/dl.txt") {
        TestResponse {
            body: b"hello from dsurf".to_vec(),
            mime: "application/octet-stream",
            disposition: Some("attachment; filename=\"dsurf test.txt\""),
        }
    } else if url.ends_with("/tool.exe") {
        TestResponse {
            body: b"MZ not really a program".to_vec(),
            mime: "application/octet-stream",
            disposition: Some("attachment; filename=\"dsurf tool.exe\""),
        }
    } else if url.ends_with(".pdf") {
        TestResponse {
            body: PDF.to_vec(),
            mime: "application/pdf",
            disposition: None,
        }
    } else {
        TestResponse {
            body: page_for(url),
            mime: "text/html; charset=utf-8",
            disposition: None,
        }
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

/// A minimal one-page PDF ("dsurf pdf").
const PDF: &[u8] = b"%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 144]/Contents 4 0 R/Resources<</Font<</F1 5 0 R>>>>>>endobj\n4 0 obj<</Length 44>>stream\nBT /F1 24 Tf 40 70 Td (dsurf pdf) Tj ET\nendstream endobj\n5 0 obj<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>endobj\ntrailer<</Root 1 0 R>>\n%%EOF\n";
