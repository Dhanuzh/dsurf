//! dsurf Shields: built-in ad, tracker and malware blocking.
//!
//! Runs natively in the browser process (not an extension, so Manifest V3
//! limits do not apply) on Brave's adblock-rust engine. One engine is shared
//! by every profile and tab.
//!
//! Modes per site (Brave Shields style):
//! - **Standard** (default): block third-party ads and trackers; first-party
//!   requests are only blocked by `$important` rules. Low breakage.
//! - **Aggressive**: block every match, first- or third-party.
//! - **Off**: block nothing on that site.
//!
//! Top-level document loads are never blocked, and a short allowlist keeps
//! browser security endpoints (CRLSets, Safe Browsing, component updates)
//! reachable whatever the lists say.

#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

use adblock::Engine;
use adblock::lists::{FilterSet, ParseOptions};
use adblock::request::Request;
use dsurf_engine::{FilterDecision, RequestFilter, ResourceKind};

pub mod lists;
pub mod rewrite;
pub mod updater;

/// Blocking mode for a site.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Off,
    Standard,
    Aggressive,
}

/// Hosts never blocked: browser security and update infrastructure.
const NEVER_BLOCK_HOSTS: &[&str] = &[
    "update.googleapis.com",
    "safebrowsing.googleapis.com",
    "clients2.google.com",
    "redirector.gvt1.com",
    "dl.google.com",
    "edgedl.me.gvt1.com",
];

/// Blocking counters (process-wide).
#[derive(Debug, Default)]
pub struct Stats {
    pub checked: AtomicU64,
    pub blocked: AtomicU64,
}

/// Snapshot of [`Stats`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct StatsSnapshot {
    pub checked: u64,
    pub blocked: u64,
}

/// The Shields blocker. Share it as `Arc<Shields>`.
pub struct Shields {
    engine: RwLock<Arc<Engine>>,
    rule_count: AtomicU64,
    default_mode: RwLock<Mode>,
    site_modes: RwLock<HashMap<String, Mode>>,
    stats: Stats,
    /// Scriptlet/redirect resources, re-applied to every new engine.
    resources: RwLock<Vec<adblock::resources::Resource>>,
    /// Elements the user zapped: site → CSS selectors.
    user_hides: RwLock<HashMap<String, Vec<String>>>,
    /// Page scripts by host, for the current engine. adblock-rust can
    /// return a different set of scriptlets for the same page on each call;
    /// a stable script lets the browser tell when it really changed.
    page_scripts: RwLock<HashMap<String, Option<String>>>,
}

impl std::fmt::Debug for Shields {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shields")
            .field(
                "rule_lists_loaded",
                &self.rule_count.load(Ordering::Relaxed),
            )
            .field("stats", &self.stats())
            .finish_non_exhaustive()
    }
}

impl Default for Shields {
    fn default() -> Self {
        Self::empty()
    }
}

/// First line of a list text that may use trusted scriptlets.
pub const TRUSTED_MARK: &str = "! dsurf-trusted-list\n";
/// Permission bit of uBO's `trusted-*` scriptlets.
pub const TRUSTED: adblock::resources::PermissionMask =
    adblock::resources::PermissionMask::from_bits(0b1);

/// Compile filter list texts into an engine.
pub fn compile(list_texts: &[String]) -> Engine {
    let mut set = FilterSet::new(false);
    for text in list_texts {
        // Lists from uBlock Origin may use its "trusted" scriptlets.
        let trusted = text.starts_with(TRUSTED_MARK);
        let opts = ParseOptions {
            permissions: if trusted {
                TRUSTED
            } else {
                adblock::resources::PermissionMask::default()
            },
            ..ParseOptions::default()
        };
        set.add_filter_list(text.clone(), opts);
    }
    Engine::new_with_filter_set(set)
}

impl Shields {
    /// No rules: blocks nothing until lists are loaded.
    pub fn empty() -> Self {
        Self::with_engine(Engine::default(), 0)
    }

    /// Build from filter-list texts (Adblock Plus / uBO syntax).
    pub fn from_lists(list_texts: &[String]) -> Self {
        Self::with_engine(compile(list_texts), list_texts.len() as u64)
    }

    fn with_engine(engine: Engine, lists: u64) -> Self {
        Self {
            engine: RwLock::new(Arc::new(engine)),
            rule_count: AtomicU64::new(lists),
            default_mode: RwLock::new(Mode::Standard),
            site_modes: RwLock::new(HashMap::new()),
            stats: Stats::default(),
            resources: RwLock::new(Vec::new()),
            user_hides: RwLock::new(HashMap::new()),
            page_scripts: RwLock::new(HashMap::new()),
        }
    }

    /// Swap in a newly compiled engine (after a list update). In-flight
    /// checks finish on the old one.
    pub fn replace_engine(&self, mut engine: Engine, lists: u64) {
        let resources = self.resources.read().expect("resources lock").clone();
        if !resources.is_empty() {
            engine.use_resources(resources);
        }
        *self.engine.write().expect("engine lock") = Arc::new(engine);
        self.page_scripts.write().expect("scripts lock").clear();
        self.rule_count.store(lists, Ordering::Relaxed);
    }

    /// Hide `selector` on `host` (and its subdomains) from now on.
    /// Returns false for selectors that could break out of a CSS rule.
    pub fn add_user_hide(&self, host: &str, selector: &str) -> bool {
        let selector = selector.trim();
        if selector.is_empty() || selector.len() > 500 || selector.contains(['{', '}', '<', ';']) {
            return false;
        }
        let host = host.trim_start_matches("www.").to_ascii_lowercase();
        let mut map = self.user_hides.write().expect("hides lock");
        let list = map.entry(host).or_default();
        if !list.iter().any(|s| s == selector) {
            list.push(selector.to_owned());
        }
        true
    }

    /// Forget every zapped element on `host`.
    pub fn clear_user_hides(&self, host: &str) {
        let host = host.trim_start_matches("www.").to_ascii_lowercase();
        self.user_hides.write().expect("hides lock").remove(&host);
    }

    pub fn user_hide_count(&self, host: &str) -> usize {
        let host = host.trim_start_matches("www.").to_ascii_lowercase();
        self.user_hides
            .read()
            .expect("hides lock")
            .get(&host)
            .map_or(0, Vec::len)
    }

    fn user_selectors_for(&self, host: &str) -> Vec<String> {
        let host = host.to_ascii_lowercase();
        let map = self.user_hides.read().expect("hides lock");
        map.iter()
            .filter(|(h, _)| host == **h || host.ends_with(&format!(".{h}")))
            .flat_map(|(_, v)| v.iter().cloned())
            .collect()
    }

    pub fn save_user_hides(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let json = serde_json::to_vec_pretty(&*self.user_hides.read().expect("hides lock"))
            .map_err(std::io::Error::other)?;
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, path)
    }

    pub fn load_user_hides(&self, path: &Path) -> usize {
        let Ok(bytes) = std::fs::read(path) else {
            return 0;
        };
        let Ok(map) = serde_json::from_slice::<HashMap<String, Vec<String>>>(&bytes) else {
            return 0;
        };
        let n = map.values().map(Vec::len).sum();
        *self.user_hides.write().expect("hides lock") = map;
        n
    }

    /// Install scriptlet resources (JSON array in adblock-rust's `Resource`
    /// format) into the current and every future engine. Returns how many.
    pub fn set_resources_json(&self, json: &[u8]) -> Result<usize, ShieldsError> {
        let resources: Vec<adblock::resources::Resource> =
            serde_json::from_slice(json).map_err(|e| ShieldsError::Deserialize(e.to_string()))?;
        let n = resources.len();
        *self.resources.write().expect("resources lock") = resources.clone();
        let mut guard = self.engine.write().expect("engine lock");
        if let Some(engine) = Arc::get_mut(&mut guard) {
            engine.use_resources(resources);
        } else {
            // Shared with in-flight checks: rebuild from a serialized copy.
            let mut fresh = Engine::default();
            if fresh.deserialize(&guard.serialize()).is_ok() {
                fresh.use_resources(resources);
                *guard = Arc::new(fresh);
            }
        }
        drop(guard);
        self.page_scripts.write().expect("scripts lock").clear();
        Ok(n)
    }

    /// Generic hiding CSS (`##.ad-slot`-style rules without a domain) for
    /// the classes and ids present on a page.
    pub fn generic_css_for(&self, url: &str, classes: &[String], ids: &[String]) -> Option<String> {
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return None;
        }
        if self.mode_for_host(host_of(url)) == Mode::Off {
            return None;
        }
        let engine = Arc::clone(&self.engine.read().expect("engine lock"));
        let res = engine.url_cosmetic_resources(url);
        if res.generichide {
            return None;
        }
        let mut selectors: Vec<String> = engine
            .hidden_class_id_selectors(classes, ids, &res.exceptions)
            .into_iter()
            .filter(|s| !s.contains(['{', '}', '<']))
            .collect();
        if selectors.is_empty() {
            return None;
        }
        selectors.sort_unstable();
        Some(
            selectors
                .chunks(100)
                .map(|c| format!("{}{{display:none!important}}", c.join(",")))
                .collect::<Vec<_>>()
                .join("\n"),
        )
    }

    /// Add or replace resources (by name) on top of the current set, e.g.
    /// uBO's scriptlets next to Brave's pack. Returns the total count.
    pub fn merge_resources_json(&self, json: &[u8]) -> Result<usize, ShieldsError> {
        let mut extra: Vec<adblock::resources::Resource> =
            serde_json::from_slice(json).map_err(|e| ShieldsError::Deserialize(e.to_string()))?;
        let mut all = self.resources.read().expect("resources lock").clone();
        let names: std::collections::HashSet<String> =
            extra.iter().map(|r| r.name.clone()).collect();
        all.retain(|r| !names.contains(&r.name));
        all.append(&mut extra);
        let bytes =
            serde_json::to_vec(&all).map_err(|e| ShieldsError::Deserialize(e.to_string()))?;
        self.set_resources_json(&bytes)
    }

    /// Scriptlets to inject into a page (`+js(...)` rules), if any.
    pub fn page_script_for(&self, url: &str) -> Option<String> {
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return None;
        }
        if self.mode_for_host(host_of(url)) == Mode::Off {
            return None;
        }
        let host = host_of(url).to_ascii_lowercase();
        if let Some(script) = self.page_scripts.read().expect("scripts lock").get(&host) {
            return script.clone();
        }
        let engine = Arc::clone(&self.engine.read().expect("engine lock"));
        let script = engine.url_cosmetic_resources(url).injected_script;
        let script = (!script.trim().is_empty()).then_some(script);
        let mut cache = self.page_scripts.write().expect("scripts lock");
        if cache.len() > 512 {
            cache.clear();
        }
        cache.entry(host).or_insert(script).clone()
    }

    /// Number of lists compiled into the current engine.
    pub fn lists_loaded(&self) -> u64 {
        self.rule_count.load(Ordering::Relaxed)
    }

    /// Serialize the compiled engine for a fast startup next time.
    pub fn serialize(&self) -> Vec<u8> {
        self.engine.read().expect("engine lock").serialize()
    }

    /// Load a previously serialized engine.
    pub fn load_serialized(&self, bytes: &[u8], lists: u64) -> Result<(), ShieldsError> {
        let mut engine = Engine::default();
        engine
            .deserialize(bytes)
            .map_err(|e| ShieldsError::Deserialize(format!("{e:?}")))?;
        self.replace_engine(engine, lists);
        Ok(())
    }

    /// Load a serialized engine from a file, if present and valid.
    pub fn load_cache_file(&self, path: &Path) -> Result<(), ShieldsError> {
        let bytes = std::fs::read(path)?;
        let lists = updater::read_manifest(path.parent().unwrap_or(Path::new(".")))
            .map(|m| m.lists.len() as u64)
            .unwrap_or(1);
        self.load_serialized(&bytes, lists)
    }

    pub fn set_default_mode(&self, mode: Mode) {
        *self.default_mode.write().expect("mode lock") = mode;
    }

    /// Override the mode for one site (`host`, e.g. `"example.com"`). The
    /// override also applies to its subdomains.
    pub fn set_site_mode(&self, host: &str, mode: Mode) {
        self.site_modes
            .write()
            .expect("site lock")
            .insert(host.to_ascii_lowercase(), mode);
    }

    pub fn clear_site_mode(&self, host: &str) {
        self.site_modes
            .write()
            .expect("site lock")
            .remove(&host.to_ascii_lowercase());
    }

    /// All per-site overrides.
    pub fn site_modes(&self) -> HashMap<String, Mode> {
        self.site_modes.read().expect("site lock").clone()
    }

    /// Persist per-site overrides (atomic write).
    pub fn save_site_modes(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let json = serde_json::to_vec_pretty(&self.site_modes()).map_err(std::io::Error::other)?;
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, path)
    }

    /// Load per-site overrides saved by [`Self::save_site_modes`]. Missing or
    /// corrupt files leave the current overrides unchanged.
    pub fn load_site_modes(&self, path: &Path) -> usize {
        let Ok(bytes) = std::fs::read(path) else {
            return 0;
        };
        let Ok(map) = serde_json::from_slice::<HashMap<String, Mode>>(&bytes) else {
            return 0;
        };
        let n = map.len();
        for (host, mode) in map {
            self.set_site_mode(&host, mode);
        }
        n
    }

    /// Effective mode for a page host: the most specific override wins.
    pub fn mode_for_host(&self, host: &str) -> Mode {
        let host = host.to_ascii_lowercase();
        let sites = self.site_modes.read().expect("site lock");
        let mut candidate = host.as_str();
        loop {
            if let Some(mode) = sites.get(candidate) {
                return *mode;
            }
            match candidate.split_once('.') {
                Some((_, parent)) if parent.contains('.') => candidate = parent,
                _ => break,
            }
        }
        *self.default_mode.read().expect("mode lock")
    }

    pub fn stats(&self) -> StatsSnapshot {
        StatsSnapshot {
            checked: self.stats.checked.load(Ordering::Relaxed),
            blocked: self.stats.blocked.load(Ordering::Relaxed),
        }
    }

    /// Core decision. See the crate docs for the policy.
    pub fn decide(&self, url: &str, first_party_url: &str, kind: ResourceKind) -> FilterDecision {
        self.stats.checked.fetch_add(1, Ordering::Relaxed);
        if kind == ResourceKind::Document {
            return FilterDecision::Allow;
        }
        if !(url.starts_with("http://")
            || url.starts_with("https://")
            || url.starts_with("ws://")
            || url.starts_with("wss://"))
        {
            return FilterDecision::Allow;
        }
        let request_host = host_of(url);
        if NEVER_BLOCK_HOSTS.contains(&request_host) {
            return FilterDecision::Allow;
        }
        let mode = self.mode_for_host(host_of(first_party_url));
        if mode == Mode::Off {
            return FilterDecision::Allow;
        }
        let Ok(request) = Request::new(url, first_party_url, kind.filter_type(), "GET") else {
            return FilterDecision::Allow;
        };
        let engine = Arc::clone(&self.engine.read().expect("engine lock"));
        let result = engine.check_network_request(&request);
        let block = match mode {
            Mode::Aggressive => result.should_block(),
            Mode::Standard => result.important || (result.should_block() && request.is_third_party),
            Mode::Off => false,
        };
        if block {
            self.stats.blocked.fetch_add(1, Ordering::Relaxed);
            FilterDecision::Block
        } else {
            FilterDecision::Allow
        }
    }
}

impl Shields {
    /// Site-specific cosmetic CSS for a page (`##` rules). Generic hiding
    /// rules need class/id discovery in the renderer and come later.
    pub fn cosmetic_css_for(&self, url: &str) -> Option<String> {
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return None;
        }
        if self.mode_for_host(host_of(url)) == Mode::Off {
            return None;
        }
        let engine = Arc::clone(&self.engine.read().expect("engine lock"));
        let resources = engine.url_cosmetic_resources(url);
        let user = self.user_selectors_for(host_of(url));
        if resources.hide_selectors.is_empty() && user.is_empty() {
            return None;
        }
        let mut selectors: Vec<&str> = resources
            .hide_selectors
            .iter()
            .map(String::as_str)
            .chain(user.iter().map(String::as_str))
            .filter(|s| !s.contains(['{', '}', '<']))
            .collect();
        selectors.sort_unstable();
        // Chunk so one invalid selector only disables its own group.
        let css = selectors
            .chunks(100)
            .map(|chunk| format!("{}{{display:none!important}}", chunk.join(",")))
            .collect::<Vec<_>>()
            .join("\n");
        Some(css)
    }
}

impl RequestFilter for Shields {
    fn check(&self, url: &str, first_party_url: &str, kind: ResourceKind) -> FilterDecision {
        self.decide(url, first_party_url, kind)
    }

    fn cosmetic_css(&self, url: &str) -> Option<String> {
        self.cosmetic_css_for(url)
    }

    fn page_script(&self, url: &str) -> Option<String> {
        self.page_script_for(url)
    }

    fn rewrite_navigation(&self, url: &str) -> Option<String> {
        if self.mode_for_host(host_of(url)) == Mode::Off {
            return None;
        }
        rewrite::rewrite_navigation(url)
    }
}

/// Host part of a URL (no port, no userinfo), lowercase not guaranteed.
fn host_of(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    if host.starts_with('[') {
        return host.split_once(']').map_or(host, |(h, _)| &h[1..]);
    }
    host.split(':').next().unwrap_or(host)
}

/// Errors from Shields.
#[derive(Debug, thiserror::Error)]
pub enum ShieldsError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("cannot load compiled engine: {0}")]
    Deserialize(String),
    #[error("network: {0}")]
    Network(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shields() -> Shields {
        Shields::from_lists(&[r"
||ads.example^
||tracker.example^$third-party
||first.example/ad.js
||evil.example^$important
@@||ads.example/allowed.js
"
        .to_owned()])
    }

    use FilterDecision::{Allow, Block};
    use ResourceKind::*;

    #[test]
    fn zapped_elements_are_hidden_per_site() {
        let sh = Shields::empty();
        assert!(sh.add_user_hide("www.news.test", "div.promo > a"));
        assert!(!sh.add_user_hide("news.test", "x{}"));
        let css = sh.cosmetic_css_for("https://m.news.test/a").expect("css");
        assert!(css.contains("div.promo > a"), "{css}");
        assert!(sh.cosmetic_css_for("https://other.test/").is_none());
        let dir = std::env::temp_dir().join(format!("dsurf-zap-{}", std::process::id()));
        sh.save_user_hides(&dir.join("zap.json")).unwrap();
        let b = Shields::empty();
        assert_eq!(b.load_user_hides(&dir.join("zap.json")), 1);
        b.clear_user_hides("news.test");
        assert_eq!(b.user_hide_count("news.test"), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn generic_cosmetic_rules_match_page_classes() {
        let sh = Shields::from_lists(&["##.ad-slot\n###sponsor\nnoads.test#@#.ad-slot".to_owned()]);
        let css = sh
            .generic_css_for(
                "https://news.test/",
                &["ad-slot".into(), "article".into()],
                &["sponsor".into()],
            )
            .expect("css");
        assert!(
            css.contains(".ad-slot") && css.contains("#sponsor"),
            "{css}"
        );
        let ex = sh.generic_css_for("https://noads.test/", &["ad-slot".into()], &[]);
        assert!(
            ex.as_ref().is_none_or(|c| !c.contains(".ad-slot")),
            "exception honoured: {ex:?}"
        );
        assert!(
            sh.generic_css_for("https://news.test/", &["article".into()], &[])
                .is_none()
        );
    }

    #[test]
    fn scriptlets_inject_resources() {
        // "window.__dsurf_test = 1;" base64
        let res = br#"[{"name": "dsurf-test.js", "aliases": [], "kind": {"mime": "application/javascript"}, "content": "d2luZG93Ll9fZHN1cmZfdGVzdCA9IDE7"}]"#;
        let sh = Shields::from_lists(&["example.com##+js(dsurf-test.js)".to_owned()]);
        assert_eq!(sh.set_resources_json(res).unwrap(), 1);
        let script = sh.page_script_for("https://example.com/").expect("script");
        assert!(script.contains("__dsurf_test"), "{script}");
        assert!(sh.page_script_for("https://other.test/").is_none());
        // Survives an engine swap (list update).
        sh.replace_engine(compile(&["example.com##+js(dsurf-test.js)".to_owned()]), 1);
        assert!(sh.page_script_for("https://example.com/").is_some());
        sh.set_site_mode("example.com", Mode::Off);
        assert!(sh.page_script_for("https://example.com/").is_none());
    }

    #[test]
    fn site_modes_persist() {
        let dir = std::env::temp_dir().join(format!("dsurf-sites-{}", std::process::id()));
        let path = dir.join("sites.json");
        let a = Shields::empty();
        a.set_site_mode("Example.com", Mode::Off);
        a.set_site_mode("news.test", Mode::Aggressive);
        a.save_site_modes(&path).unwrap();
        let b = Shields::empty();
        assert_eq!(b.load_site_modes(&path), 2);
        assert_eq!(b.mode_for_host("www.example.com"), Mode::Off);
        assert_eq!(b.mode_for_host("news.test"), Mode::Aggressive);
        assert_eq!(b.load_site_modes(&dir.join("missing.json")), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn blocks_third_party_ads_in_standard() {
        let s = shields();
        assert_eq!(
            s.decide(
                "https://ads.example/banner.png",
                "https://news.test/",
                Image
            ),
            Block
        );
        assert_eq!(
            s.decide("https://tracker.example/t.js", "https://news.test/", Script),
            Block
        );
        assert_eq!(
            s.decide("https://cdn.news.test/app.js", "https://news.test/", Script),
            Allow
        );
    }

    #[test]
    fn exceptions_win() {
        let s = shields();
        assert_eq!(
            s.decide(
                "https://ads.example/allowed.js",
                "https://news.test/",
                Script
            ),
            Allow
        );
    }

    #[test]
    fn standard_spares_first_party_aggressive_does_not() {
        let s = shields();
        let (url, page) = ("https://first.example/ad.js", "https://first.example/");
        assert_eq!(s.decide(url, page, Script), Allow);
        s.set_default_mode(Mode::Aggressive);
        assert_eq!(s.decide(url, page, Script), Block);
    }

    #[test]
    fn important_blocks_even_first_party_in_standard() {
        let s = shields();
        assert_eq!(
            s.decide("https://evil.example/x.js", "https://evil.example/", Script),
            Block
        );
    }

    #[test]
    fn documents_and_security_endpoints_never_blocked() {
        let s = Shields::from_lists(&["||googleapis.com^\n||ads.example^".to_owned()]);
        assert_eq!(
            s.decide("https://ads.example/", "https://ads.example/", Document),
            Allow
        );
        assert_eq!(
            s.decide(
                "https://update.googleapis.com/service/update2",
                "https://news.test/",
                Xhr
            ),
            Allow
        );
    }

    #[test]
    fn site_mode_overrides_apply_to_subdomains() {
        let s = shields();
        s.set_site_mode("news.test", Mode::Off);
        assert_eq!(s.mode_for_host("www.news.test"), Mode::Off);
        assert_eq!(
            s.decide("https://ads.example/b.png", "https://www.news.test/", Image),
            Allow
        );
        s.clear_site_mode("news.test");
        assert_eq!(
            s.decide("https://ads.example/b.png", "https://www.news.test/", Image),
            Block
        );
    }

    #[test]
    fn stats_count() {
        let s = shields();
        s.decide("https://ads.example/1.png", "https://news.test/", Image);
        s.decide("https://cdn.news.test/2.png", "https://news.test/", Image);
        assert_eq!(
            s.stats(),
            StatsSnapshot {
                checked: 2,
                blocked: 1
            }
        );
    }

    #[test]
    fn serialize_round_trip() {
        let a = shields();
        let b = Shields::empty();
        b.load_serialized(&a.serialize(), 1).unwrap();
        assert_eq!(
            b.decide("https://ads.example/x.png", "https://news.test/", Image),
            Block
        );
    }

    #[test]
    fn non_http_never_checked_against_lists() {
        let s = Shields::from_lists(&["*".to_owned()]);
        assert_eq!(
            s.decide("data:image/png;base64,AA", "https://news.test/", Image),
            Allow
        );
        assert_eq!(
            s.decide("chrome://settings", "chrome://settings", Other),
            Allow
        );
    }

    #[test]
    fn cosmetic_css_for_site_rules() {
        let s = Shields::from_lists(&[
            "news.test##.ad-banner\nnews.test###sponsor\nother.test##.x".to_owned(),
        ]);
        let css = s.cosmetic_css_for("https://www.news.test/a").unwrap();
        assert!(
            css.contains(".ad-banner") && css.contains("#sponsor"),
            "{css}"
        );
        assert!(!css.contains(".x"));
        assert!(css.ends_with("{display:none!important}"));
        assert!(s.cosmetic_css_for("https://clean.test/").is_none());
        s.set_site_mode("news.test", Mode::Off);
        assert!(s.cosmetic_css_for("https://www.news.test/a").is_none());
    }

    #[test]
    fn host_parsing() {
        assert_eq!(
            host_of("https://user:pw@Example.com:8443/p?q#f"),
            "Example.com"
        );
        assert_eq!(host_of("http://[::1]:80/"), "::1");
        assert_eq!(host_of("https://a.b.c"), "a.b.c");
    }

    #[test]
    fn engine_is_shareable_across_threads() {
        let s = Arc::new(shields());
        let handles: Vec<_> = (0..4)
            .map(|i| {
                let s = Arc::clone(&s);
                std::thread::spawn(move || {
                    s.decide(
                        &format!("https://ads.example/{i}.png"),
                        "https://news.test/",
                        Image,
                    )
                })
            })
            .collect();
        for h in handles {
            assert_eq!(h.join().unwrap(), Block);
        }
    }
}
