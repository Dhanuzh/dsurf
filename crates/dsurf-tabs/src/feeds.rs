//! Minimal RSS 2.0 / Atom parser for live folders: item titles and links
//! only. Feeds are untrusted: links must be http(s), text is plain.

/// (title, link) of the first `max` items.
pub fn parse_feed(xml: &str, max: usize) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let (open, close) = if xml.contains("<entry") {
        ("<entry", "</entry>")
    } else {
        ("<item", "</item>")
    };
    let mut rest = xml;
    while out.len() < max {
        let Some(i) = rest.find(open) else { break };
        let after = &rest[i..];
        let Some(j) = after.find(close) else { break };
        let block = &after[..j];
        rest = &after[j + close.len()..];
        let title = tag_text(block, "title").unwrap_or_default();
        let link = tag_text(block, "link")
            .filter(|l| !l.is_empty())
            .or_else(|| attr_link(block))
            .unwrap_or_default();
        let link = link.trim().to_owned();
        if link.starts_with("https://") || link.starts_with("http://") {
            let title = if title.trim().is_empty() {
                link.clone()
            } else {
                title.trim().chars().take(200).collect()
            };
            out.push((title, link));
        }
    }
    out
}

/// Text inside `<tag ...>…</tag>`, CDATA unwrapped, entities decoded,
/// inner markup stripped.
fn tag_text(block: &str, tag: &str) -> Option<String> {
    let start = block.find(&format!("<{tag}"))?;
    let after = &block[start..];
    let gt = after.find('>')?;
    if after[..gt].ends_with('/') {
        return None; // self-closing (Atom <link href=…/>)
    }
    let body = &after[gt + 1..];
    let end = body.find(&format!("</{tag}>"))?;
    let mut text = body[..end].trim().to_owned();
    if let Some(inner) = text
        .strip_prefix("<![CDATA[")
        .and_then(|t| t.strip_suffix("]]>"))
    {
        text = inner.to_owned();
    }
    Some(decode(&strip_tags(&text)))
}

/// Atom `<link href="…"/>` (prefers rel="alternate" or no rel).
fn attr_link(block: &str) -> Option<String> {
    let mut best = None;
    let mut rest = block;
    while let Some(i) = rest.find("<link") {
        let after = &rest[i..];
        let end = after.find('>')?;
        let tag = &after[..end];
        rest = &after[end..];
        let href = attr(tag, "href")?;
        let rel = attr(tag, "rel");
        if rel.as_deref().is_none_or(|r| r == "alternate") {
            return Some(decode(&href));
        }
        best.get_or_insert(decode(&href));
    }
    best
}

fn attr(tag: &str, name: &str) -> Option<String> {
    for q in ['"', '\''] {
        let pat = format!("{name}={q}");
        if let Some(i) = tag.find(&pat) {
            let v = &tag[i + pat.len()..];
            return Some(v[..v.find(q)?].to_owned());
        }
    }
    None
}

fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

fn decode(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rss() {
        let xml = r#"<rss><channel><title>Blog</title>
          <item><title><![CDATA[Hello & <b>world</b>]]></title><link>https://ex.test/1</link></item>
          <item><title>Two &amp; three</title><link> https://ex.test/2 </link></item>
          <item><title>Evil</title><link>javascript:alert(1)</link></item>
        </channel></rss>"#;
        let items = parse_feed(xml, 10);
        assert_eq!(
            items,
            vec![
                ("Hello & world".into(), "https://ex.test/1".into()),
                ("Two & three".into(), "https://ex.test/2".into()),
            ]
        );
    }

    #[test]
    fn atom() {
        let xml = r#"<feed><entry><title type="html">Post A</title>
          <link rel="replies" href="https://ex.test/a#c"/><link href="https://ex.test/a"/></entry>
          <entry><title>Post B</title><link rel="alternate" href='https://ex.test/b?x=1&amp;y=2'/></entry></feed>"#;
        let items = parse_feed(xml, 1);
        assert_eq!(items, vec![("Post A".into(), "https://ex.test/a".into())]);
        assert_eq!(parse_feed(xml, 5)[1].1, "https://ex.test/b?x=1&y=2");
    }

    #[test]
    fn garbage_is_empty() {
        assert!(parse_feed("<html>not a feed</html>", 5).is_empty());
        assert!(parse_feed("<item><title>x", 5).is_empty());
    }
}
