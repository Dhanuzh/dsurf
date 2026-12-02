//! Network request filtering hook (implemented by dsurf Shields).
//!
//! Backends call [`RequestFilter::check`] for every network request before it
//! is sent. It runs on the engine's network thread, so implementations must
//! be fast and thread-safe.

use serde::{Deserialize, Serialize};

/// What kind of resource a request loads. Mirrors the request types filter
/// lists understand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceKind {
    /// Top-level page load.
    Document,
    /// iframe load.
    Subdocument,
    Stylesheet,
    Script,
    Image,
    Font,
    Media,
    Xhr,
    Ping,
    Object,
    Other,
}

impl ResourceKind {
    /// Request-type name used by Adblock Plus / uBlock Origin filter syntax.
    pub fn filter_type(self) -> &'static str {
        match self {
            ResourceKind::Document => "document",
            ResourceKind::Subdocument => "sub_frame",
            ResourceKind::Stylesheet => "stylesheet",
            ResourceKind::Script => "script",
            ResourceKind::Image => "image",
            ResourceKind::Font => "font",
            ResourceKind::Media => "media",
            ResourceKind::Xhr => "xmlhttprequest",
            ResourceKind::Ping => "ping",
            ResourceKind::Object => "object",
            ResourceKind::Other => "other",
        }
    }
}

/// Verdict for one request.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum FilterDecision {
    #[default]
    Allow,
    Block,
}

/// A network request filter.
pub trait RequestFilter: Send + Sync {
    /// `url` is the request URL; `first_party_url` the top-level page URL
    /// (equal to `url` for document loads).
    fn check(&self, url: &str, first_party_url: &str, kind: ResourceKind) -> FilterDecision;

    /// CSS to inject into the page at `url` (cosmetic filtering: hide ad
    /// slots). `None` when there is nothing to hide. Called on the UI thread
    /// at main-frame load start.
    fn cosmetic_css(&self, _url: &str) -> Option<String> {
        None
    }

    /// Rewrite a top-level navigation before it is sent (tracking-parameter
    /// stripping, De-AMP). `None` keeps the URL. Called on the IO thread.
    fn rewrite_navigation(&self, _url: &str) -> Option<String> {
        None
    }

    /// Script to run in the page as early as possible (ad-block scriptlets
    /// such as cookie-banner rejecters). Called on the UI thread at
    /// main-frame load start.
    fn page_script(&self, _url: &str) -> Option<String> {
        None
    }
}
