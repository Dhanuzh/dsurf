//! Work skills and agent memory.
//!
//! Skills are saved methods ("compare options: a table of price, delivery,
//! returns…") picked when starting a Work; they shape its plan, helpers and
//! write-up. Memory is a short list of facts the user asked the agent to
//! remember ("I live in Bengaluru", "prices in INR"); every agent run and
//! Work sees them. Both are plain JSON next to the agent cache, and both
//! are the user's own text, so they are passed to the model as the user's
//! words (not web content).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Most facts kept in memory.
const MAX_FACTS: usize = 50;
/// Longest fact or skill text kept.
const MAX_FACT: usize = 300;
const MAX_SKILL: usize = 2000;
/// Most skills kept.
const MAX_SKILLS: usize = 40;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Skill {
    pub name: String,
    pub text: String,
}

fn dir() -> Option<PathBuf> {
    // Next to the agent cache; without one (selftest, probes) a throwaway
    // folder, never the user's own.
    Some(
        crate::agent_host::CACHE_PATH
            .get()
            .and_then(|p| p.parent().map(PathBuf::from))
            .unwrap_or_else(|| {
                std::env::temp_dir().join(format!("dsurf-skills-{}", std::process::id()))
            }),
    )
}

fn read<T: for<'de> Deserialize<'de>>(name: &str) -> Option<T> {
    let b = std::fs::read(dir()?.join(name)).ok()?;
    serde_json::from_slice(&b).ok()
}

fn write<T: Serialize>(name: &str, v: &T) {
    let Some(d) = dir() else { return };
    let _ = std::fs::create_dir_all(&d);
    let tmp = d.join(format!("{name}.tmp"));
    if std::fs::write(&tmp, serde_json::to_vec_pretty(v).unwrap_or_default()).is_ok() {
        let _ = std::fs::rename(tmp, d.join(name));
    }
}

fn clip(s: &str, n: usize) -> String {
    s.trim().chars().take(n).collect()
}

// ------------------------------------------------------------ memory

pub fn memory() -> Vec<String> {
    read("agent-memory.json").unwrap_or_default()
}

pub fn set_memory(facts: Vec<String>) {
    let mut out: Vec<String> = Vec::new();
    for f in facts {
        let f = clip(&f, MAX_FACT);
        if !f.is_empty() && !out.iter().any(|x| x.eq_ignore_ascii_case(&f)) {
            out.push(f);
        }
    }
    out.truncate(MAX_FACTS);
    write("agent-memory.json", &out);
}

/// Add a fact (kept once). False when it was already there or empty.
pub fn remember(fact: &str) -> bool {
    let fact = clip(fact, MAX_FACT);
    let mut m = memory();
    if fact.is_empty() || m.iter().any(|x| x.eq_ignore_ascii_case(&fact)) {
        return false;
    }
    m.push(fact);
    if m.len() > MAX_FACTS {
        m.remove(0);
    }
    set_memory(m);
    true
}

/// "remember that I live in Pune" / "Remember: prices in INR" → the fact.
pub fn remember_request(text: &str) -> Option<String> {
    let t = text.trim();
    let lower = t.to_lowercase();
    for p in [
        "remember that ",
        "remember: ",
        "remember:",
        "please remember that ",
        "please remember ",
    ] {
        if lower.starts_with(p) {
            let fact = t[p.len()..].trim().trim_end_matches('.').trim();
            return (!fact.is_empty()).then(|| fact.to_owned());
        }
    }
    None
}

/// The memory as a turn of conversation for the model, if there is any.
pub fn memory_turn() -> Option<(String, String)> {
    let m = memory();
    if m.is_empty() {
        return None;
    }
    let list: Vec<String> = m.iter().map(|f| format!("- {f}")).collect();
    Some((
        format!(
            "Things I asked you to remember about me (use them when they matter):\n{}",
            list.join("\n")
        ),
        "Noted, I will keep these in mind.".into(),
    ))
}

// ------------------------------------------------------------ skills

/// Skills offered before the user saves their own.
fn starter_skills() -> Vec<Skill> {
    let s = |n: &str, t: &str| Skill {
        name: n.into(),
        text: t.into(),
    };
    vec![
        s(
            "Compare options",
            "Find the main options. Compare them in a table: price, key features, limits, and who each suits best. End with a clear recommendation and why.",
        ),
        s(
            "Find the best price",
            "Check at least three sellers. Report total price with delivery, delivery time, return policy and seller rating in a table, cheapest first. Link each offer.",
        ),
        s(
            "Research a topic",
            "Give a short summary first, then the key points with a source link for each. Note where sources disagree. Prefer recent, primary sources.",
        ),
        s(
            "Plan a trip",
            "Make a day-by-day plan with times, travel between places, and rough costs. List bookings to make, in order, with links.",
        ),
    ]
}

pub fn skills() -> Vec<Skill> {
    read("work-skills.json").unwrap_or_else(starter_skills)
}

pub fn set_skills(list: Vec<Skill>) {
    let mut out: Vec<Skill> = Vec::new();
    for s in list {
        let name = clip(&s.name, 60);
        let text = clip(&s.text, MAX_SKILL);
        if name.is_empty()
            || text.is_empty()
            || out.iter().any(|x| x.name.eq_ignore_ascii_case(&name))
        {
            continue;
        }
        out.push(Skill { name, text });
    }
    out.truncate(MAX_SKILLS);
    write("work-skills.json", &out);
}

/// What a Work adds to its goal: the chosen skill's method and the memory.
pub fn work_context(skill: &str) -> String {
    let mut out = String::new();
    if let Some(s) = skills()
        .into_iter()
        .find(|s| s.name.eq_ignore_ascii_case(skill.trim()))
    {
        out.push_str(&format!(
            "\n\nHow to do it (my \"{}\" method): {}",
            s.name, s.text
        ));
    }
    if let Some((facts, _)) = memory_turn() {
        out.push_str("\n\n");
        out.push_str(&facts);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remember_requests() {
        assert_eq!(
            remember_request("Remember that I live in Pune.").as_deref(),
            Some("I live in Pune")
        );
        assert_eq!(
            remember_request("remember: prices in INR").as_deref(),
            Some("prices in INR")
        );
        assert_eq!(remember_request("what do you remember?"), None);
        assert_eq!(remember_request("remember that "), None);
    }

    #[test]
    fn starters_exist() {
        assert!(starter_skills().iter().any(|s| s.name == "Compare options"));
    }
}
