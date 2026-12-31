//! Looks at every page load before it is sent: known dangerous sites
//! (lists kept on this computer, so no address leaves it), addresses made
//! to look like a well-known site, and `http` addresses, which are tried
//! over `https` first.
//!
//! [`check`] runs inside the engine's load callback: it only reads memory.

use std::collections::HashSet;
use std::path::Path;
use std::sync::RwLock;
use std::time::Duration;

use dsurf_engine_tauri::NavCheck;

/// Lists of dangerous hosts (malware-filter project: OpenPhish, PhishTank,
/// URLhaus and others). Downloaded, never shipped.
const LISTS: &[(&str, &str)] = &[
    (
        "phishing-hosts",
        "https://malware-filter.gitlab.io/malware-filter/phishing-filter-domains.txt",
    ),
    (
        "malware-hosts",
        "https://malware-filter.gitlab.io/malware-filter/urlhaus-filter-domains-online.txt",
    ),
];

/// The lists change through the day.
const MAX_AGE: Duration = Duration::from_secs(12 * 3600);
const MAX_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Default)]
struct State {
    /// Dangerous hosts.
    bad: HashSet<String>,
    /// Hosts the user chose to open anyway (this run only).
    allowed: HashSet<String>,
}

static STATE: RwLock<Option<State>> = RwLock::new(None);

fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> R {
    let mut s = STATE.write().unwrap_or_else(|e| e.into_inner());
    f(s.get_or_insert_with(State::default))
}

/// Sites whose names are copied most by phishing pages.
const KNOWN: &[&str] = &[
    "adobe.com",
    "airbnb.com",
    "aliexpress.com",
    "amazon.com",
    "amazon.in",
    "americanexpress.com",
    "apple.com",
    "atlassian.com",
    "axisbank.com",
    "bankofamerica.com",
    "binance.com",
    "booking.com",
    "chase.com",
    "citibank.com",
    "coinbase.com",
    "discord.com",
    "dropbox.com",
    "ebay.com",
    "facebook.com",
    "fedex.com",
    "flipkart.com",
    "github.com",
    "gitlab.com",
    "google.com",
    "hdfcbank.com",
    "icicibank.com",
    "icloud.com",
    "instagram.com",
    "linkedin.com",
    "live.com",
    "mastercard.com",
    "metamask.io",
    "microsoft.com",
    "microsoftonline.com",
    "netflix.com",
    "office.com",
    "outlook.com",
    "paypal.com",
    "paytm.com",
    "pinterest.com",
    "reddit.com",
    "roblox.com",
    "salesforce.com",
    "slack.com",
    "spotify.com",
    "steamcommunity.com",
    "steampowered.com",
    "telegram.org",
    "twitter.com",
    "wellsfargo.com",
    "whatsapp.com",
    "wikipedia.org",
    "yahoo.com",
    "youtube.com",
    "zoho.com",
    "zoom.us",
];

/// Services that put another site's name in front of their own on purpose
/// (security gateways, translators, page caches).
const WRAPPERS: &[&str] = &[
    "mcas.ms",
    "mcas-gov.us",
    "translate.goog",
    "googleusercontent.com",
    "ampproject.org",
    "web.archive.org",
    "archive.org",
];

fn host_of(url: &str) -> Option<String> {
    let u = url::Url::parse(url).ok()?;
    if !matches!(u.scheme(), "http" | "https") {
        return None;
    }
    Some(u.host_str()?.trim_end_matches('.').to_ascii_lowercase())
}

/// The part of a host someone registers: `a.b.example.co.uk` →
/// `example.co.uk`.
pub fn site_of(host: &str) -> &str {
    let parts: Vec<&str> = host.split('.').collect();
    let n = parts.len();
    if n <= 2 || host.parse::<std::net::IpAddr>().is_ok() {
        return host;
    }
    let two = parts[n - 1].len() == 2
        && matches!(
            parts[n - 2],
            "co" | "com"
                | "net"
                | "org"
                | "gov"
                | "edu"
                | "ac"
                | "or"
                | "ne"
                | "go"
                | "gob"
                | "gen"
                | "firm"
                | "nic"
                | "bank"
        );
    let keep = if two { 3 } else { 2 };
    let skip: usize = parts[..n - keep.min(n)].iter().map(|p| p.len() + 1).sum();
    &host[skip..]
}

/// A name as the eye reads it: letters that look alike become one.
fn skeleton(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.chars() {
        out.push(match c {
            '0' | 'о' | 'ο' | 'օ' | 'ö' | 'ó' | 'ò' | 'ô' | 'õ' | 'ø' | 'ọ' | 'ơ' => {
                'o'
            }
            '1' | 'l' | 'ı' | 'і' | 'ì' | 'í' | 'î' | 'ï' | 'ι' | 'ӏ' | 'ł' | 'ḷ' | '|' | 'i' => {
                'l'
            }
            '3' | 'е' | 'è' | 'é' | 'ê' | 'ë' | 'ė' | 'ę' | 'ẹ' | 'ε' => 'e',
            '4' | '@' | 'а' | 'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ạ' | 'ą' | 'α' | 'ɑ' => {
                'a'
            }
            '5' | 'ѕ' | 'ś' | 'š' | 'ş' | 'ș' | 'ṣ' => 's',
            '7' | 'т' | 'τ' | 'ţ' | 'ț' | 'ṭ' => 't',
            '8' | 'в' | 'β' => 'b',
            '9' | 'ɡ' | 'ğ' | 'ġ' | 'ģ' => 'g',
            'с' | 'ç' | 'ć' | 'č' | 'ċ' => 'c',
            'р' | 'ρ' => 'p',
            'у' | 'ý' | 'ÿ' | 'γ' => 'y',
            'х' | 'χ' => 'x',
            'к' | 'κ' | 'ķ' => 'k',
            'м' => 'm',
            'н' => 'h',
            'ñ' | 'ń' | 'ň' | 'ņ' | 'ṇ' | 'п' => 'n',
            'ú' | 'ù' | 'û' | 'ü' | 'ū' | 'ų' | 'ụ' | 'υ' => 'u',
            'ѵ' | 'ν' => 'v',
            'ԝ' | 'ẃ' | 'ẁ' | 'ŵ' | 'ẅ' | 'ω' => 'w',
            'ź' | 'ž' | 'ż' | 'ẓ' => 'z',
            c => c,
        });
    }
    // Pairs of letters that read as one.
    out.replace("rn", "m").replace("vv", "w").replace("cl", "d")
}

/// The well-known site `host` pretends to be, if any.
fn pretends(host: &str) -> Option<&'static str> {
    let site = site_of(host);
    if KNOWN.contains(&site) || WRAPPERS.iter().any(|w| on_site(host, w)) {
        return None;
    }
    let (shown, _) = idna::domain_to_unicode(site);
    let name = shown.split('.').next().unwrap_or("");
    let ascii = site.split('.').next().unwrap_or("");
    // "paypal.com.login-check.example": the real name in front.
    let front = &host[..host.len() - site.len()];
    for known in KNOWN {
        let label = known.split('.').next().unwrap_or("");
        // Only names read differently from what they are: "amazon.de" and
        // "live.example" are not disguised.
        if name != label && ascii != label && label.len() > 3 && skeleton(name) == skeleton(label) {
            return Some(known);
        }
        if front
            .strip_suffix('.')
            .is_some_and(|f| on_site(f, known) && !f.contains("proxy"))
        {
            return Some(known);
        }
    }
    None
}

fn on_site(host: &str, site: &str) -> bool {
    host == site
        || host
            .strip_suffix(site)
            .is_some_and(|rest| rest.ends_with('.'))
}

/// Names that never have a public certificate: this computer, the local
/// network, plain names of a company network.
fn is_local(host: &str) -> bool {
    host.parse::<std::net::IpAddr>().is_ok()
        || host.starts_with('[')
        || !host.contains('.')
        || [
            ".localhost",
            ".local",
            ".internal",
            ".intranet",
            ".lan",
            ".home",
            ".corp",
            ".private",
            ".home.arpa",
            ".test",
            ".onion",
        ]
        .iter()
        .any(|s| host.ends_with(s))
}

fn is_bad(bad: &HashSet<String>, host: &str) -> bool {
    if bad.is_empty() {
        return false;
    }
    let mut h = host;
    loop {
        if bad.contains(h) {
            return true;
        }
        match h.split_once('.') {
            Some((_, rest)) if rest.contains('.') => h = rest,
            _ => return false,
        }
    }
}

fn decide(
    url: &str,
    bad: &HashSet<String>,
    allowed: &HashSet<String>,
    http_ok: &[String],
    https_first: bool,
    warn_sites: bool,
) -> NavCheck {
    let Some(host) = host_of(url) else {
        return NavCheck::Go;
    };
    if warn_sites && !allowed.contains(&host) {
        if is_bad(bad, &host) {
            return NavCheck::Hold("danger".into());
        }
        if let Some(real) = pretends(&host) {
            return NavCheck::Hold(format!("look:{real}"));
        }
    }
    if https_first
        && let Some(rest) = url.strip_prefix("http://")
        && !is_local(&host)
        && !http_ok.contains(&host)
        && url::Url::parse(url).is_ok_and(|u| u.port().is_none())
    {
        return NavCheck::Secure(format!("https://{rest}"));
    }
    NavCheck::Go
}

/// The engine's question before a page load.
pub fn check(url: &str) -> NavCheck {
    let s = STATE.read().unwrap_or_else(|e| e.into_inner());
    let none = State::default();
    let s = s.as_ref().unwrap_or(&none);
    crate::prefs::with(|p| {
        decide(
            url,
            &s.bad,
            &s.allowed,
            &p.http_sites,
            p.https_first,
            p.warn_sites,
        )
    })
}

/// Open `host` without a warning until dsurf closes.
pub fn allow(url: &str) {
    if let Some(h) = host_of(url) {
        with_state(|s| s.allowed.insert(h));
    }
}

/// Remember that `url`'s site only works without encryption.
pub fn allow_http(url: &str) {
    if let Some(h) = host_of(url) {
        crate::prefs::update(|p| {
            if !p.http_sites.contains(&h) {
                p.http_sites.push(h);
            }
        });
    }
}

fn parse(text: &str) -> impl Iterator<Item = String> + '_ {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#') && l.contains('.') && !l.contains('/'))
        .map(str::to_ascii_lowercase)
}

fn load(dir: &Path) -> usize {
    let mut bad = HashSet::new();
    for (id, _) in LISTS {
        if let Ok(text) = std::fs::read_to_string(dir.join(format!("{id}.txt"))) {
            bad.extend(parse(&text));
        }
    }
    let n = bad.len();
    with_state(|s| s.bad = bad);
    n
}

/// Load the saved lists, then keep them fresh, on a thread of their own.
pub fn start(dir: std::path::PathBuf) {
    let _ = std::thread::Builder::new()
        .name("dsurf-guard".into())
        .spawn(move || {
            let n = load(&dir);
            crate::log(&format!("dsurf guard: {n} dangerous hosts known"));
            loop {
                if crate::prefs::with(|p| p.warn_sites) && refresh(&dir) {
                    let n = load(&dir);
                    crate::log(&format!("dsurf guard: lists updated, {n} dangerous hosts"));
                }
                std::thread::sleep(Duration::from_secs(1800));
            }
        });
}

/// Download the lists that are old. True when one changed.
fn refresh(dir: &Path) -> bool {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        .user_agent("dsurf")
        .build()
        .into();
    let mut changed = false;
    for (id, url) in LISTS {
        let path = dir.join(format!("{id}.txt"));
        let fresh = std::fs::metadata(&path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age < MAX_AGE);
        if fresh {
            continue;
        }
        let text = agent.get(*url).call().ok().and_then(|mut r| {
            r.body_mut()
                .with_config()
                .limit(MAX_BYTES)
                .read_to_string()
                .ok()
        });
        // An empty or strange answer must not wipe the list we have.
        if let Some(text) = text
            && parse(&text).take(100).count() == 100
            && std::fs::create_dir_all(dir).is_ok()
        {
            let tmp = path.with_extension("tmp");
            if std::fs::write(&tmp, text)
                .and_then(|()| std::fs::rename(&tmp, &path))
                .is_ok()
            {
                changed = true;
            }
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(url: &str) -> NavCheck {
        let bad = ["evil.example".to_owned(), "bad.github.io".to_owned()].into();
        let ok = ["fine.evil.example".to_owned()].into();
        decide(url, &bad, &ok, &["old.example".to_owned()], true, true)
    }

    #[test]
    fn dangerous_hosts_and_their_subdomains() {
        let danger = NavCheck::Hold("danger".into());
        assert_eq!(at("https://evil.example/x"), danger);
        assert_eq!(at("https://a.b.evil.example/"), danger);
        assert_eq!(at("https://notevil.example/"), NavCheck::Go);
        assert_eq!(at("https://bad.github.io/"), danger);
        assert_eq!(at("https://good.github.io/"), NavCheck::Go);
        assert_eq!(at("https://fine.evil.example/"), NavCheck::Go);
    }

    #[test]
    fn lookalikes() {
        for (host, real) in [
            ("paypa1.com", "paypal.com"),
            ("www.rnicrosoft.com", "microsoft.com"),
            ("g00gle.com", "google.com"),
            ("xn--pypal-4ve.com", "paypal.com"), // Cyrillic а
            ("paypal.com.verify-login.example", "paypal.com"),
            (
                "login.microsoftonline.com.evil.co.uk",
                "microsoftonline.com",
            ),
        ] {
            assert_eq!(pretends(host), Some(real), "{host}");
        }
        for host in [
            "paypal.com",
            "www.paypal.com",
            "amazon.de",
            "amazon.co.uk",
            "apple.example",
            "teams.microsoft.com.mcas.ms",
            "www-google-com.translate.goog",
            "www.google.com.ezproxy.uni.edu",
            "github.io",
            "example.com",
            "google.co.in",
        ] {
            assert_eq!(pretends(host), None, "{host}");
        }
    }

    #[test]
    fn https_first_leaves_local_names_alone() {
        assert_eq!(
            at("http://site.example/a?b=1#c"),
            NavCheck::Secure("https://site.example/a?b=1#c".into())
        );
        for url in [
            "http://localhost:3000/",
            "http://127.0.0.1/",
            "http://192.168.1.1/",
            "http://[::1]/",
            "http://intranet/",
            "http://printer.local/",
            "http://build.corp/",
            "http://site.example:8080/",
            "http://old.example/",
            "https://site.example/",
            "about:blank",
        ] {
            assert_eq!(at(url), NavCheck::Go, "{url}");
        }
    }

    #[test]
    fn registrable_part() {
        assert_eq!(site_of("a.b.example.com"), "example.com");
        assert_eq!(site_of("www.shop.co.uk"), "shop.co.uk");
        assert_eq!(site_of("example.com"), "example.com");
        assert_eq!(site_of("10.0.0.1"), "10.0.0.1");
    }

    #[test]
    fn list_lines() {
        let l: Vec<String> = parse("# note\n\nBad.Example\n1.2.3.4\nx/y.z\n").collect();
        assert_eq!(l, ["bad.example", "1.2.3.4"]);
    }
}
