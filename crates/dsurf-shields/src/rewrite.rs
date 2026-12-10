//! Navigation rewrites (Brave Shields parity): strip tracking query
//! parameters and skip Google AMP wrappers. Applied to top-level navigations
//! only, before the request is sent.

/// Query parameters that only identify the click/campaign.
const TRACKING_PARAMS: &[&str] = &[
    "fbclid",
    "gclid",
    "gclsrc",
    "dclid",
    "gbraid",
    "wbraid",
    "msclkid",
    "mc_eid",
    "mc_cid",
    "igshid",
    "yclid",
    "twclid",
    "ttclid",
    "li_fat_id",
    "_hsenc",
    "_hsmi",
    "__hssc",
    "__hstc",
    "__hsfp",
    "hsCtaTracking",
    "mkt_tok",
    "oly_anon_id",
    "oly_enc_id",
    "vero_conv",
    "vero_id",
    "wickedid",
    "rb_clickid",
    "s_cid",
    "ck_subscriber_id",
    "_openstat",
    "srsltid",
];

/// Prefixes of tracking parameters (`utm_source`, `utm_medium`, ...).
const TRACKING_PREFIXES: &[&str] = &["utm_"];

fn is_tracking(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    TRACKING_PARAMS.iter().any(|p| p.eq_ignore_ascii_case(name))
        || TRACKING_PREFIXES.iter().any(|p| lower.starts_with(p))
}

/// Remove tracking parameters. `None` if nothing changed.
pub fn strip_tracking_params(url: &str) -> Option<String> {
    let (before_fragment, fragment) = match url.split_once('#') {
        Some((b, f)) => (b, Some(f)),
        None => (url, None),
    };
    let (base, query) = before_fragment.split_once('?')?;
    let kept: Vec<&str> = query
        .split('&')
        .filter(|pair| {
            let name = pair.split('=').next().unwrap_or(pair);
            !name.is_empty() && !is_tracking(name)
        })
        .collect();
    let original_count = query.split('&').filter(|p| !p.is_empty()).count();
    if kept.len() == original_count {
        return None;
    }
    let mut out = base.to_owned();
    if !kept.is_empty() {
        out.push('?');
        out.push_str(&kept.join("&"));
    }
    if let Some(f) = fragment {
        out.push('#');
        out.push_str(f);
    }
    Some(out)
}

/// More click identifiers, removed only from links being copied (shared
/// links carry who shared them; navigation leaves these alone).
const SHARE_PARAMS: &[&str] = &[
    "gad_source",
    "gad_campaignid",
    "_gl",
    "_ga",
    "ysclid",
    "rdt_cid",
    "epik",
    "irclickid",
    "cjevent",
    "elqtrackid",
    "elqtrack",
    "trk_contact",
    "trk_msg",
    "trk_module",
    "trk_sid",
];
const SHARE_PREFIXES: &[&str] = &["pk_", "mtm_", "piwik_", "matomo_", "hsa_"];

/// Per-site share/referral parameters (host suffix, parameter names).
const SITE_SHARE_PARAMS: &[(&[&str], &[&str])] = &[
    (&["youtube.com", "youtu.be"], &["si", "pp", "feature"]),
    (&["open.spotify.com"], &["si", "nd", "context"]),
    (&["instagram.com"], &["igsh", "img_index"]),
    (&["x.com", "twitter.com"], &["s", "t", "ref_src", "ref_url"]),
    (&["threads.net", "threads.com"], &["xmt", "slof"]),
    (
        &["tiktok.com"],
        &[
            "is_from_webapp",
            "sender_device",
            "sender_web_id",
            "_r",
            "_t",
        ],
    ),
    (
        &["linkedin.com"],
        &[
            "trk",
            "trackingid",
            "lipi",
            "midtoken",
            "midsig",
            "trkemail",
        ],
    ),
    (&["reddit.com"], &["share_id", "ref_source", "ref_campaign"]),
    (&["facebook.com"], &["mibextid", "sfnsn", "rdid"]),
    (
        &[
            "amazon.com",
            "amazon.co.uk",
            "amazon.de",
            "amazon.fr",
            "amazon.it",
            "amazon.es",
            "amazon.ca",
            "amazon.co.jp",
            "amazon.in",
            "amazon.com.au",
        ],
        &[
            "_encoding",
            "psc",
            "ref",
            "ref_",
            "tag",
            "linkcode",
            "linkid",
            "camp",
            "creative",
            "creativeasin",
            "content-id",
            "crid",
            "sprefix",
            "qid",
            "sr",
            "dib",
            "dib_tag",
        ],
    ),
];

fn host_of(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit_once('@').map_or(host, |(_, h)| h);
    let host = host.split(':').next().unwrap_or(host);
    host.strip_prefix("www.").unwrap_or(host)
}

fn is_share_tracking(name: &str, host: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if is_tracking(name)
        || SHARE_PARAMS.contains(&lower.as_str())
        || SHARE_PREFIXES.iter().any(|p| lower.starts_with(p))
    {
        return true;
    }
    let lower_host = host.to_ascii_lowercase();
    SITE_SHARE_PARAMS.iter().any(|(hosts, params)| {
        hosts
            .iter()
            .any(|h| lower_host == *h || lower_host.ends_with(&format!(".{h}")))
            && (params.contains(&lower.as_str())
                || (hosts.contains(&"amazon.com")
                    && (lower.starts_with("pd_rd_") || lower.starts_with("pf_rd_"))))
    })
}

/// A link as it should be copied or shared: AMP unwrapped and tracking,
/// campaign and per-site share parameters removed. Non-web URLs unchanged.
pub fn clean_link(url: &str) -> String {
    let url = url.trim();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return url.to_owned();
    }
    let unwrapped = de_amp(url);
    let url = unwrapped.as_deref().unwrap_or(url);
    let host = host_of(url).to_owned();
    let (before_fragment, fragment) = match url.split_once('#') {
        Some((b, f)) => (b, Some(f)),
        None => (url, None),
    };
    let Some((base, query)) = before_fragment.split_once('?') else {
        return url.to_owned();
    };
    let kept: Vec<&str> = query
        .split('&')
        .filter(|pair| {
            let name = pair.split('=').next().unwrap_or(pair);
            !name.is_empty() && !is_share_tracking(name, &host)
        })
        .collect();
    let mut out = base.to_owned();
    if !kept.is_empty() {
        out.push('?');
        out.push_str(&kept.join("&"));
    }
    if let Some(f) = fragment {
        out.push('#');
        out.push_str(f);
    }
    out
}

/// `https://www.google.com/amp/s/example.com/a` -> `https://example.com/a`.
pub fn de_amp(url: &str) -> Option<String> {
    let rest = url
        .strip_prefix("https://www.google.")
        .or_else(|| url.strip_prefix("https://google."))?;
    let (_tld, path) = rest.split_once('/')?;
    let target = path.strip_prefix("amp/s/")?;
    if target.is_empty() || target.starts_with('/') {
        return None;
    }
    Some(format!("https://{target}"))
}

/// All navigation rewrites, applied in order. `None` if unchanged.
pub fn rewrite_navigation(url: &str) -> Option<String> {
    let amp = de_amp(url);
    let current = amp.as_deref().unwrap_or(url);
    match strip_tracking_params(current) {
        Some(stripped) => Some(stripped),
        None => amp,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_tracking_keeps_the_rest() {
        assert_eq!(
            strip_tracking_params(
                "https://shop.test/p?id=7&utm_source=x&UTM_Medium=y&fbclid=z#top"
            ),
            Some("https://shop.test/p?id=7#top".into())
        );
        assert_eq!(
            strip_tracking_params("https://shop.test/p?gclid=1"),
            Some("https://shop.test/p".into())
        );
        assert_eq!(
            strip_tracking_params("https://shop.test/p?id=7&page=2"),
            None
        );
        assert_eq!(strip_tracking_params("https://shop.test/p"), None);
        // Not a tracking param, just a similar name.
        assert_eq!(strip_tracking_params("https://shop.test/?utmost=1"), None);
    }

    #[test]
    fn de_amps_google_wrappers() {
        assert_eq!(
            de_amp("https://www.google.com/amp/s/news.test/story/1.amp"),
            Some("https://news.test/story/1.amp".into())
        );
        assert_eq!(
            de_amp("https://www.google.co.in/amp/s/a.test/x"),
            Some("https://a.test/x".into())
        );
        assert_eq!(de_amp("https://www.google.com/search?q=amp"), None);
        assert_eq!(de_amp("https://news.test/amp/s/x"), None);
    }

    #[test]
    fn combined() {
        assert_eq!(
            rewrite_navigation("https://www.google.com/amp/s/news.test/a?utm_source=g&id=1"),
            Some("https://news.test/a?id=1".into())
        );
        assert_eq!(rewrite_navigation("https://news.test/a"), None);
    }

    #[test]
    fn clean_link_for_sharing() {
        assert_eq!(
            clean_link("https://x.com/a/status/1?s=20&t=abc&utm_source=x#top"),
            "https://x.com/a/status/1#top"
        );
        assert_eq!(
            clean_link("https://www.youtube.com/watch?v=abc&si=xyz&feature=share"),
            "https://www.youtube.com/watch?v=abc"
        );
        assert_eq!(
            clean_link("https://www.amazon.de/dp/B0?tag=aff-21&pd_rd_w=1&th=1"),
            "https://www.amazon.de/dp/B0?th=1"
        );
        // Same names on other sites are kept.
        assert_eq!(
            clean_link("https://news.test/a?s=2&t=3&gad_source=1"),
            "https://news.test/a?s=2&t=3"
        );
        assert_eq!(
            clean_link("mailto:a@b.test?utm_source=1"),
            "mailto:a@b.test?utm_source=1"
        );
        assert_eq!(clean_link("https://a.test/p"), "https://a.test/p");
    }
}
