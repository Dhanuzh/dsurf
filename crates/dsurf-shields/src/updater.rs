//! Filter-list cache and updater.
//!
//! Layout of the cache directory (`<User Data>/Shields`):
//!
//! ```text
//! lists/<id>.txt     raw list text
//! manifest.json      per-list ETag, Last-Modified, fetch time
//! engine.dat         compiled engine (adblock-rust serialization)
//! ```
//!
//! [`update`] refreshes lists older than `max_age` using conditional requests
//! (ETag / If-Modified-Since) and recompiles only when something changed.
//! Failed downloads keep the previous copy. Runs off the UI thread.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::lists::ListSource;
use crate::{Shields, ShieldsError, compile};

/// Default refresh interval.
pub const MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);

const ENGINE_FILE: &str = "engine.dat";
const MANIFEST_FILE: &str = "manifest.json";
const MAX_LIST_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ListMeta {
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    /// Seconds since the Unix epoch.
    pub fetched_at: u64,
    pub bytes: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Manifest {
    pub lists: BTreeMap<String, ListMeta>,
}

/// Outcome of [`update`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpdateReport {
    pub downloaded: Vec<String>,
    pub not_modified: Vec<String>,
    pub fresh: Vec<String>,
    pub failed: Vec<(String, String)>,
    pub recompiled: bool,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn list_path(dir: &Path, id: &str) -> PathBuf {
    dir.join("lists").join(format!("{id}.txt"))
}

/// Read the manifest, if any.
pub fn read_manifest(dir: &Path) -> Option<Manifest> {
    let bytes = std::fs::read(dir.join(MANIFEST_FILE)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn write_manifest(dir: &Path, manifest: &Manifest) -> Result<(), ShieldsError> {
    let json = serde_json::to_vec_pretty(manifest).expect("manifest serializes");
    write_atomic(&dir.join(MANIFEST_FILE), &json)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), ShieldsError> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Load the fastest available state into `shields`: the compiled engine if
/// present, otherwise compile cached list texts. Returns lists loaded.
/// Scriptlet resources cache file.
pub const RESOURCES_FILE: &str = "resources.json";

pub fn load_cached(shields: &Shields, dir: &Path, sources: &[&ListSource]) -> u64 {
    if let Ok(bytes) = std::fs::read(dir.join(RESOURCES_FILE)) {
        let _ = shields.set_resources_json(&bytes);
    }
    if let Ok(bytes) = std::fs::read(dir.join(UBO_ASSEMBLED_FILE)) {
        let _ = shields.merge_resources_json(&bytes);
    }
    if shields.load_cache_file(&dir.join(ENGINE_FILE)).is_ok() {
        return shields.lists_loaded();
    }
    let texts = cached_texts(dir, sources);
    if texts.is_empty() {
        return 0;
    }
    let n = texts.len() as u64;
    shields.replace_engine(compile(&texts), n);
    let _ = write_atomic(&dir.join(ENGINE_FILE), &shields.serialize());
    n
}

fn cached_texts(dir: &Path, sources: &[&ListSource]) -> Vec<String> {
    sources
        .iter()
        .filter_map(|s| {
            let text = std::fs::read_to_string(list_path(dir, s.id)).ok()?;
            // uBlock Origin's own lists may use its trusted scriptlets.
            Some(if s.id.starts_with("ubo-") {
                format!("{}{text}", crate::TRUSTED_MARK)
            } else {
                text
            })
        })
        .collect()
}

/// Refresh stale lists and recompile into `shields` if anything changed.
pub fn update(
    shields: &Shields,
    dir: &Path,
    sources: &[&ListSource],
    max_age: Duration,
) -> Result<UpdateReport, ShieldsError> {
    std::fs::create_dir_all(dir.join("lists"))?;
    let mut manifest = read_manifest(dir).unwrap_or_default();
    let mut report = UpdateReport::default();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        .http_status_as_error(false)
        .user_agent("dsurf-shields")
        .build()
        .into();

    for source in sources {
        let meta = manifest.lists.get(source.id).cloned().unwrap_or_default();
        let have_file = list_path(dir, source.id).exists();
        if have_file && now().saturating_sub(meta.fetched_at) < max_age.as_secs() {
            report.fresh.push(source.id.to_owned());
            continue;
        }
        match fetch(&agent, source, if have_file { Some(&meta) } else { None }) {
            Ok(Fetched::NotModified) => {
                manifest.lists.insert(
                    source.id.to_owned(),
                    ListMeta {
                        fetched_at: now(),
                        ..meta
                    },
                );
                report.not_modified.push(source.id.to_owned());
            }
            Ok(Fetched::Body {
                text,
                etag,
                last_modified,
            }) => {
                write_atomic(&list_path(dir, source.id), text.as_bytes())?;
                manifest.lists.insert(
                    source.id.to_owned(),
                    ListMeta {
                        etag,
                        last_modified,
                        fetched_at: now(),
                        bytes: text.len() as u64,
                    },
                );
                report.downloaded.push(source.id.to_owned());
            }
            Err(e) => report.failed.push((source.id.to_owned(), e)),
        }
    }
    write_manifest(dir, &manifest)?;

    let engine_missing = !dir.join(ENGINE_FILE).exists();
    if !report.downloaded.is_empty() || engine_missing || shields.lists_loaded() == 0 {
        let texts = cached_texts(dir, sources);
        if !texts.is_empty() {
            let n = texts.len() as u64;
            shields.replace_engine(compile(&texts), n);
            write_atomic(&dir.join(ENGINE_FILE), &shields.serialize())?;
            report.recompiled = true;
        }
    }
    Ok(report)
}

/// uBlock Origin's scriptlet modules (GPL-3.0; downloaded at runtime,
/// never shipped). dsurf's UI converts them to adblock-rust resources.
pub const UBO_RESOURCES_API: &str =
    "https://api.github.com/repos/gorhill/uBlock/contents/src/js/resources";
const UBO_RAW: &str = "https://raw.githubusercontent.com/gorhill/uBlock/master/src/js/resources/";
/// Assembled uBO resources (written by the UI converter).
pub const UBO_ASSEMBLED_FILE: &str = "ubo-resources.json";

/// Download uBO's resource modules into `dir/ubo/` if older than `max_age`.
/// Returns true when new files were fetched (the UI should re-assemble).
pub fn update_ubo_modules(dir: &Path, max_age: Duration) -> Result<bool, ShieldsError> {
    let ubo = dir.join("ubo");
    let stamp = ubo.join(".fetched");
    let fresh = std::fs::metadata(&stamp)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age < max_age);
    if fresh {
        return Ok(false);
    }
    std::fs::create_dir_all(&ubo)?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        .http_status_as_error(false)
        .user_agent("dsurf-shields")
        .build()
        .into();
    let listing: serde_json::Value = agent
        .get(UBO_RESOURCES_API)
        .call()
        .map_err(|e| ShieldsError::Network(e.to_string()))?
        .body_mut()
        .read_to_string()
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .ok_or_else(|| ShieldsError::Network("bad uBO listing".into()))?;
    let names: Vec<String> = listing
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| f["name"].as_str())
        .filter(|n| {
            n.ends_with(".js")
                && n.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
        })
        .map(str::to_owned)
        .collect();
    if !names.iter().any(|n| n == "scriptlets.js") {
        return Err(ShieldsError::Network("unexpected uBO layout".into()));
    }
    for name in &names {
        let mut resp = agent
            .get(&format!("{UBO_RAW}{name}"))
            .call()
            .map_err(|e| ShieldsError::Network(e.to_string()))?;
        if resp.status().as_u16() != 200 {
            return Err(ShieldsError::Network(format!(
                "{name}: HTTP {}",
                resp.status()
            )));
        }
        let text = resp
            .body_mut()
            .read_to_string()
            .map_err(|e| ShieldsError::Network(e.to_string()))?;
        write_atomic(&ubo.join(name), text.as_bytes())?;
    }
    // Modules import a few helpers from `src/js/` ("../name.js"); fetch
    // those (and whatever they import the same way) into `ubo/_up/`.
    let up = ubo.join("_up");
    std::fs::create_dir_all(&up)?;
    let up_raw = UBO_RAW
        .trim_end_matches('/')
        .rsplit_once('/')
        .map_or(UBO_RAW, |(base, _)| base);
    let mut queue: Vec<String> = Vec::new();
    let scan = |text: &str, queue: &mut Vec<String>| {
        for part in text.split("'../").skip(1) {
            if let Some(name) = part.split('\'').next()
                && name.ends_with(".js")
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
                && !queue.iter().any(|q| q == name)
            {
                queue.push(name.to_owned());
            }
        }
    };
    for name in &names {
        if let Ok(t) = std::fs::read_to_string(ubo.join(name)) {
            scan(&t, &mut queue);
        }
    }
    let mut i = 0;
    while i < queue.len() && i < 20 {
        let name = queue[i].clone();
        let mut resp = agent
            .get(&format!("{up_raw}/{name}"))
            .call()
            .map_err(|e| ShieldsError::Network(e.to_string()))?;
        if resp.status().as_u16() == 200 {
            let text = resp
                .body_mut()
                .read_to_string()
                .map_err(|e| ShieldsError::Network(e.to_string()))?;
            write_atomic(&up.join(&name), text.as_bytes())?;
            // Their own relative imports ("./x.js") live next to them.
            for part in text.split("from './").skip(1) {
                if let Some(n) = part.split('\'').next()
                    && n.ends_with(".js")
                    && n.chars()
                        .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
                    && !queue.iter().any(|q| q == n)
                {
                    queue.push(n.to_owned());
                }
            }
        }
        i += 1;
    }
    write_atomic(&stamp, b"ok")?;
    Ok(true)
}

/// Refresh the scriptlet resource pack (`resources.json`) if stale and
/// install it. Returns true if a new pack was downloaded.
pub fn update_resources(
    shields: &Shields,
    dir: &Path,
    max_age: Duration,
) -> Result<bool, ShieldsError> {
    std::fs::create_dir_all(dir)?;
    let mut manifest = read_manifest(dir).unwrap_or_default();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        .http_status_as_error(false)
        .user_agent("dsurf-shields")
        .build()
        .into();
    let res = &crate::lists::RESOURCES;
    let meta = manifest.lists.get(res.id).cloned().unwrap_or_default();
    let have = dir.join(RESOURCES_FILE).exists();
    if have && now().saturating_sub(meta.fetched_at) < max_age.as_secs() {
        return Ok(false);
    }
    let fetched = match fetch(&agent, res, have.then_some(&meta)) {
        Ok(f) => f,
        Err(e) => return Err(ShieldsError::Network(e)),
    };
    let downloaded = match fetched {
        Fetched::NotModified => {
            if let Some(m) = manifest.lists.get_mut(res.id) {
                m.fetched_at = now();
            }
            false
        }
        Fetched::Body {
            text,
            etag,
            last_modified,
        } => {
            shields.set_resources_json(text.as_bytes())?;
            write_atomic(&dir.join(RESOURCES_FILE), text.as_bytes())?;
            manifest.lists.insert(
                res.id.to_owned(),
                ListMeta {
                    etag,
                    last_modified,
                    fetched_at: now(),
                    bytes: text.len() as u64,
                },
            );
            true
        }
    };
    write_manifest(dir, &manifest)?;
    Ok(downloaded)
}

enum Fetched {
    NotModified,
    Body {
        text: String,
        etag: Option<String>,
        last_modified: Option<String>,
    },
}

fn fetch(
    agent: &ureq::Agent,
    source: &ListSource,
    meta: Option<&ListMeta>,
) -> Result<Fetched, String> {
    let mut request = agent.get(source.url);
    if let Some(meta) = meta {
        if let Some(etag) = &meta.etag {
            request = request.header("If-None-Match", etag);
        }
        if let Some(lm) = &meta.last_modified {
            request = request.header("If-Modified-Since", lm);
        }
    }
    let mut response = request.call().map_err(|e| e.to_string())?;
    let status = response.status().as_u16();
    if status == 304 {
        return Ok(Fetched::NotModified);
    }
    if !(200..300).contains(&status) {
        return Err(format!("HTTP {status}"));
    }
    let header = |name: &str| {
        response
            .headers()
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned)
    };
    let (etag, last_modified) = (header("etag"), header("last-modified"));
    let text = response
        .body_mut()
        .with_config()
        .limit(MAX_LIST_BYTES)
        .read_to_string()
        .map_err(|e| e.to_string())?;
    if !looks_like_filter_list(&text) {
        return Err("response does not look like a filter list".into());
    }
    Ok(Fetched::Body {
        text,
        etag,
        last_modified,
    })
}

/// Guard against captive portals and error pages replacing a list.
fn looks_like_filter_list(text: &str) -> bool {
    let head = text.trim_start();
    !head.is_empty() && !head.starts_with("<!") && !head.to_ascii_lowercase().starts_with("<html")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(tag: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("dsurf-shields-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("lists")).unwrap();
        d
    }

    const SRC: ListSource = ListSource {
        id: "t",
        name: "t",
        url: "https://invalid.test/t.txt",
        default_on: true,
    };

    #[test]
    fn load_cached_compiles_and_writes_engine() {
        let dir = tmpdir("cache");
        std::fs::write(list_path(&dir, "t"), "||ads.example^\n").unwrap();
        let s = Shields::empty();
        assert_eq!(load_cached(&s, &dir, &[&SRC]), 1);
        assert!(dir.join(ENGINE_FILE).exists());
        // Second load uses engine.dat.
        let s2 = Shields::empty();
        load_cached(&s2, &dir, &[&SRC]);
        assert_eq!(
            s2.decide(
                "https://ads.example/a.png",
                "https://news.test/",
                dsurf_engine::ResourceKind::Image
            ),
            dsurf_engine::FilterDecision::Block
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fresh_lists_are_not_refetched() {
        let dir = tmpdir("fresh");
        std::fs::write(list_path(&dir, "t"), "||ads.example^\n").unwrap();
        let mut m = Manifest::default();
        m.lists.insert(
            "t".into(),
            ListMeta {
                fetched_at: now(),
                ..Default::default()
            },
        );
        write_manifest(&dir, &m).unwrap();
        let s = Shields::empty();
        let r = update(&s, &dir, &[&SRC], MAX_AGE).unwrap();
        assert_eq!(r.fresh, vec!["t".to_owned()]);
        assert!(r.failed.is_empty());
        assert!(r.recompiled, "engine.dat missing, so it must compile");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn failed_download_keeps_old_copy() {
        let dir = tmpdir("fail");
        std::fs::write(list_path(&dir, "t"), "||ads.example^\n").unwrap();
        let s = Shields::empty();
        let r = update(&s, &dir, &[&SRC], Duration::ZERO).unwrap();
        assert_eq!(r.failed.len(), 1);
        assert!(list_path(&dir, "t").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_html_error_pages() {
        assert!(!looks_like_filter_list(
            "<!DOCTYPE html><title>Login</title>"
        ));
        assert!(!looks_like_filter_list("  <html>"));
        assert!(looks_like_filter_list("[Adblock Plus 2.0]\n||ads.example^"));
    }

    /// Downloads the real default lists (~5 MB). Run with
    /// `cargo test -p dsurf-shields -- --ignored --nocapture`.
    #[test]
    #[ignore = "network"]
    fn real_lists_block_known_trackers() {
        use dsurf_engine::{FilterDecision::*, ResourceKind::*};
        let dir = tmpdir("real");
        let sources: Vec<_> = crate::lists::default_lists().collect();
        let s = Shields::empty();
        let t = std::time::Instant::now();
        let r = update(&s, &dir, &sources, MAX_AGE).unwrap();
        println!("update: {:?} in {:?}", r, t.elapsed());
        assert!(
            r.failed.len() < sources.len(),
            "every list failed: {:?}",
            r.failed
        );
        let engine_bytes = std::fs::metadata(dir.join(ENGINE_FILE)).unwrap().len();
        println!(
            "lists={} engine.dat={} KB",
            s.lists_loaded(),
            engine_bytes / 1024
        );

        let page = "https://www.example-news.com/article";
        let cases = [
            (
                "https://www.google-analytics.com/analytics.js",
                Script,
                Block,
            ),
            (
                "https://securepubads.g.doubleclick.net/tag/js/gpt.js",
                Script,
                Block,
            ),
            (
                "https://connect.facebook.net/en_US/fbevents.js",
                Script,
                Block,
            ),
            (
                "https://static.doubleclick.net/instream/ad_status.js",
                Script,
                Block,
            ),
            (
                "https://cdnjs.cloudflare.com/ajax/libs/jquery/3.7.1/jquery.min.js",
                Script,
                Allow,
            ),
            ("https://www.example-news.com/static/app.js", Script, Allow),
            (
                "https://fonts.gstatic.com/s/roboto/v30/a.woff2",
                Font,
                Allow,
            ),
        ];
        for (url, kind, want) in cases.clone() {
            assert_eq!(s.decide(url, page, kind), want, "{url}");
        }
        // Startup path: load compiled engine from disk.
        let t = std::time::Instant::now();
        let s2 = Shields::empty();
        load_cached(&s2, &dir, &sources);
        println!("cold load from engine.dat: {:?}", t.elapsed());
        assert_eq!(s2.decide(cases[0].0, page, Script), Block);
        // Throughput.
        let t = std::time::Instant::now();
        for i in 0..10_000 {
            s2.decide(
                &format!("https://cdn{}.example-news.com/img/{i}.png", i % 50),
                page,
                Image,
            );
        }
        println!("10k checks: {:?}", t.elapsed());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
