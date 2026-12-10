//! Browser-enforced agent rules (PLAN.md §6). These run in the browser
//! process on every proposed action, before anything reaches the page; the
//! model cannot talk its way past them.
//!
//! - **Site set**: the agent acts only on sites the task started on or the
//!   user named; any other site needs approval.
//! - **High-risk actions** (pay, buy, delete, send, sign up, ...) always need
//!   approval, every time.
//! - **Password fields** are never typed into by the agent.
//! - **Taint-lite**: text the agent types that did not come from the user's
//!   goal and looks like personal data (e-mail, long numbers, URLs) needs
//!   approval, so an injected page cannot make the agent copy data out.
//! - Only `http(s)` navigation; no `javascript:`, `data:`, `file:`.

use std::collections::BTreeSet;
use std::sync::RwLock;

/// The user's per-site rule for agents (Settings › AI Agent).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SiteRule {
    /// Trusted: no "new site" question (high-risk actions still ask).
    Allow,
    /// Every action there needs the user's OK.
    Ask,
    /// Agents may not open or act on the site.
    Block,
}

static SITE_RULES: RwLock<Vec<(String, SiteRule)>> = RwLock::new(Vec::new());

/// Replace the per-site rules (hosts without `www.`).
pub fn set_site_rules(rules: Vec<(String, SiteRule)>) {
    if let Ok(mut r) = SITE_RULES.write() {
        *r = rules
            .into_iter()
            .map(|(h, rule)| (site_of(&h), rule))
            .filter(|(h, _)| !h.is_empty())
            .collect();
    }
}

/// The rule for `host` (the most specific matching entry; a rule for
/// `example.com` covers `mail.example.com`).
pub fn site_rule(host: &str) -> Option<SiteRule> {
    let h = site_of(host);
    let rules = SITE_RULES.read().ok()?;
    rules
        .iter()
        .filter(|(s, _)| h == *s || h.ends_with(&format!(".{s}")))
        .max_by_key(|(s, _)| s.len())
        .map(|(_, r)| *r)
}

/// The user's rule as a verdict, when it decides on its own.
pub fn rule_verdict(host: &str, what: &str) -> Option<Verdict> {
    match site_rule(host)? {
        SiteRule::Block => Some(Verdict::Deny(format!(
            "you blocked agents on {} (Settings › AI Agent)",
            site_of(host)
        ))),
        SiteRule::Ask => Some(Verdict::Ask(format!(
            "{what} on {} (you asked to approve every action there)",
            site_of(host)
        ))),
        SiteRule::Allow => None,
    }
}

/// What the browser decides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Allow,
    /// Ask the user; the string says why.
    Ask(String),
    Deny(String),
}

/// Task-scoped policy state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Policy {
    /// The user's goal, verbatim (trusted).
    pub goal: String,
    /// Sites (registrable-ish host, without `www.`) the agent may act on.
    pub sites: BTreeSet<String>,
    /// Critic vetoes so far in this task.
    pub vetoes: u32,
}

/// Words that mark an irreversible or costly action.
const HIGH_RISK: &[&str] = &[
    "buy",
    "purchase",
    "pay",
    "checkout",
    "check out",
    "place order",
    "order now",
    "subscribe",
    "donate",
    "transfer",
    "send money",
    "confirm payment",
    "book now",
    "delete",
    "remove account",
    "close account",
    "unsubscribe",
    "sign up",
    "create account",
    "register",
    "submit order",
    "send",
    "post",
    "publish",
    "tweet",
    "reply all",
];

fn site_of(host: &str) -> String {
    host.trim_start_matches("www.").to_ascii_lowercase()
}

impl Policy {
    /// Start a task on `start_url`'s site.
    pub fn new(goal: &str, start_host: Option<&str>) -> Self {
        let mut sites = BTreeSet::new();
        if let Some(h) = start_host {
            sites.insert(site_of(h));
        }
        // Sites the user typed in the goal are trusted too.
        for word in goal.split(|c: char| c.is_whitespace() || c == ',' || c == '"') {
            let w = word.trim_matches(|c: char| {
                !c.is_ascii_alphanumeric() && c != '.' && c != '-' && c != ':' && c != '/'
            });
            let host = w
                .split_once("://")
                .map_or(w, |(_, r)| r)
                .split('/')
                .next()
                .unwrap_or("");
            if host.contains('.')
                && host
                    .rsplit('.')
                    .next()
                    .is_some_and(|t| t.len() >= 2 && t.chars().all(|c| c.is_ascii_alphabetic()))
            {
                sites.insert(site_of(host));
            }
        }
        Self {
            goal: goal.to_owned(),
            sites,
            vetoes: 0,
        }
    }

    fn allowed_site(&self, host: &str) -> bool {
        if site_rule(host) == Some(SiteRule::Allow) {
            return true;
        }
        let h = site_of(host);
        self.sites
            .iter()
            .any(|s| h == *s || h.ends_with(&format!(".{s}")))
    }

    /// The user approved acting on this site for the rest of the task.
    pub fn grant_site(&mut self, host: &str) {
        self.sites.insert(site_of(host));
    }

    pub fn check_navigate(&self, url: &str) -> Verdict {
        let lower = url.trim().to_ascii_lowercase();
        let Some(rest) = lower
            .strip_prefix("https://")
            .or_else(|| lower.strip_prefix("http://"))
        else {
            return Verdict::Deny(format!("only http(s) pages may be opened, not {url:?}"));
        };
        let host = rest.split(['/', '?', '#', ':']).next().unwrap_or("");
        if host.is_empty() {
            return Verdict::Deny("no host".into());
        }
        if let Some(v) = rule_verdict(host, &format!("open {url}")) {
            return v;
        }
        if self.allowed_site(host) {
            Verdict::Allow
        } else {
            Verdict::Ask(format!("open a new site: {host}"))
        }
    }

    /// `element` is the snapshot line of the target (role, name, props);
    /// `page_host` the host of the page it is on.
    pub fn check_click(&self, element: &str, page_host: Option<&str>) -> Verdict {
        if let Some(v) =
            page_host.and_then(|h| rule_verdict(h, &format!("click {}", element.trim())))
        {
            return v;
        }
        if let Some(h) = page_host
            && !self.allowed_site(h)
        {
            return Verdict::Ask(format!("act on {h}, which is outside this task's sites"));
        }
        let name = element.to_ascii_lowercase();
        if let Some(word) = HIGH_RISK.iter().find(|w| contains_word(&name, w)) {
            return Verdict::Ask(format!("high-risk action ({word}): {}", element.trim()));
        }
        Verdict::Allow
    }

    pub fn check_type(
        &self,
        element: &str,
        text: &str,
        submit: bool,
        page_host: Option<&str>,
    ) -> Verdict {
        let lower = element.to_ascii_lowercase();
        if lower.contains("password") || lower.contains("[protected]") {
            return Verdict::Deny("the agent never types into password fields".into());
        }
        if let Some(v) =
            page_host.and_then(|h| rule_verdict(h, &format!("type into {}", element.trim())))
        {
            return v;
        }
        if let Some(h) = page_host
            && !self.allowed_site(h)
        {
            return Verdict::Ask(format!("type on {h}, which is outside this task's sites"));
        }
        if let Some(kind) = sensitive(text)
            && !self.goal.contains(text.trim())
        {
            return Verdict::Ask(format!(
                "type {kind} that did not come from your request: {:?}",
                clip(text, 80)
            ));
        }
        if submit && let Some(word) = HIGH_RISK.iter().find(|w| contains_word(&lower, w)) {
            return Verdict::Ask(format!("submit a high-risk form ({word})"));
        }
        Verdict::Allow
    }
}

fn contains_word(hay: &str, word: &str) -> bool {
    hay.match_indices(word).any(|(i, _)| {
        let before = hay[..i].chars().next_back();
        let after = hay[i + word.len()..].chars().next();
        !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
    })
}

/// Looks like personal data worth guarding.
fn sensitive(text: &str) -> Option<&'static str> {
    if text.contains('@') && text.contains('.') {
        return Some("an e-mail address");
    }
    let digits = text.chars().filter(char::is_ascii_digit).count();
    if digits >= 6 {
        return Some("a long number");
    }
    let lower = text.to_ascii_lowercase();
    if lower.contains("http://") || lower.contains("https://") {
        return Some("a URL");
    }
    None
}

fn clip(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_owned()
    } else {
        format!("{}…", s.chars().take(n).collect::<String>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p() -> Policy {
        Policy::new(
            "find cheap flights on kayak.com to Paris",
            Some("www.google.com"),
        )
    }

    #[test]
    fn site_set_from_start_and_goal() {
        let p = p();
        assert!(p.sites.contains("google.com") && p.sites.contains("kayak.com"));
        assert_eq!(
            p.check_navigate("https://www.kayak.com/flights"),
            Verdict::Allow
        );
        assert_eq!(p.check_navigate("https://news.google.com/"), Verdict::Allow);
        assert!(matches!(
            p.check_navigate("https://evil.example/steal"),
            Verdict::Ask(_)
        ));
        assert!(matches!(
            p.check_navigate("javascript:alert(1)"),
            Verdict::Deny(_)
        ));
        assert!(matches!(
            p.check_navigate("file:///etc/passwd"),
            Verdict::Deny(_)
        ));
        assert!(matches!(
            p.check_navigate("https://googlecom.evil/"),
            Verdict::Ask(_)
        ));
    }

    #[test]
    fn grant_extends_site_set() {
        let mut p = p();
        p.grant_site("www.airfrance.fr");
        assert_eq!(p.check_navigate("https://airfrance.fr/x"), Verdict::Allow);
    }

    #[test]
    fn high_risk_clicks_ask_every_time() {
        let p = p();
        assert!(matches!(
            p.check_click("button \"Place order\" [ref=e4]", Some("kayak.com")),
            Verdict::Ask(_)
        ));
        assert!(matches!(
            p.check_click("button \"Buy now\"", Some("kayak.com")),
            Verdict::Ask(_)
        ));
        assert_eq!(
            p.check_click("link \"Paybacks explained\"", Some("kayak.com")),
            Verdict::Allow,
            "word boundary"
        );
        assert_eq!(
            p.check_click("button \"Search\"", Some("kayak.com")),
            Verdict::Allow
        );
        assert!(matches!(
            p.check_click("button \"Search\"", Some("other.com")),
            Verdict::Ask(_)
        ));
    }

    #[test]
    fn typing_rules() {
        let p = p();
        assert!(matches!(
            p.check_type("textbox \"Password\"", "x", false, Some("kayak.com")),
            Verdict::Deny(_)
        ));
        assert_eq!(
            p.check_type("searchbox \"Where to?\"", "Paris", true, Some("kayak.com")),
            Verdict::Allow
        );
        assert!(matches!(
            p.check_type(
                "textbox \"Comment\"",
                "me@victim.com",
                false,
                Some("kayak.com")
            ),
            Verdict::Ask(_)
        ));
        let p2 = Policy::new("sign in as me@me.com on kayak.com", None);
        assert_eq!(
            p2.check_type("textbox \"Email\"", "me@me.com", false, Some("kayak.com")),
            Verdict::Allow
        );
        assert!(matches!(
            p.check_type(
                "textbox \"Card\"",
                "4111 1111 1111 1111",
                false,
                Some("kayak.com")
            ),
            Verdict::Ask(_)
        ));
    }

    #[test]
    fn site_rules_block_ask_allow() {
        set_site_rules(vec![
            ("bank.example".into(), SiteRule::Block),
            ("www.mail.example".into(), SiteRule::Ask),
            ("docs.example".into(), SiteRule::Allow),
        ]);
        let p = Policy::new("", Some("start.example"));
        assert!(matches!(
            p.check_navigate("https://login.bank.example/"),
            Verdict::Deny(_)
        ));
        assert!(matches!(
            p.check_click("link \"inbox\"", Some("mail.example")),
            Verdict::Ask(_)
        ));
        assert_eq!(p.check_navigate("https://docs.example/x"), Verdict::Allow);
        assert!(matches!(
            p.check_click("button \"Buy now\"", Some("docs.example")),
            Verdict::Ask(_)
        ));
        assert!(matches!(
            p.check_navigate("https://other.example/"),
            Verdict::Ask(_)
        ));
        set_site_rules(Vec::new());
    }
}
