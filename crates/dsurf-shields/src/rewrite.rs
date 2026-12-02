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
}
