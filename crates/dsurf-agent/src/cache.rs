//! Action cache (PLAN.md §5.2 "Workflows"): a successful Agent run is
//! recorded per (site, goal) and replayed later with **zero model calls**.
//!
//! Steps are stored by *element description* (the snapshot line without
//! its ref, e.g. `searchbox "Search"`), not by ref, so they survive a page
//! reload. On replay each step finds the element again in a fresh
//! snapshot; if any step cannot be matched or fails, the replay stops and
//! the caller falls back to the model (self-healing), and the new run
//! replaces the cached one. Every replayed step still goes through the
//! browser's safety policy and approvals.

use std::collections::HashMap;
use std::path::Path;

use dsurf_llm::Llm;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::run::{AgentEvent, Host, Mode, Observation, act, host_of, step};
use crate::safety::Policy;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CachedStep {
    pub tool: String,
    /// Element description for ref-taking tools.
    pub element: Option<String>,
    /// Tool input with the ref removed.
    pub input: Value,
}

impl CachedStep {
    pub(crate) fn from_call(obs: &Observation, tool: &str, input: &Value) -> Self {
        let element = input["ref"].as_str().and_then(|r| {
            let tag = format!("[ref={r}]");
            obs.snapshot
                .text
                .lines()
                .find(|l| l.contains(&tag))
                .map(describe)
        });
        let mut input = input.clone();
        if let Some(o) = input.as_object_mut() {
            o.remove("ref");
        }
        Self {
            tool: tool.to_owned(),
            element,
            input,
        }
    }
}

/// Snapshot line without indentation, list marker and ref.
fn describe(line: &str) -> String {
    let l = line.trim().trim_start_matches("- ");
    match l.find(" [ref=") {
        Some(i) => {
            let rest = &l[i + 1..];
            let after = rest.find(']').map_or("", |j| &rest[j + 1..]);
            format!("{}{}", &l[..i], after).trim().to_owned()
        }
        None => l.to_owned(),
    }
}

/// Find the ref of the element described by `desc` in a fresh snapshot.
fn find_ref(obs: &Observation, desc: &str) -> Option<String> {
    obs.snapshot.text.lines().find_map(|l| {
        if describe(l) != desc {
            return None;
        }
        let i = l.find("[ref=")?;
        let r = &l[i + 5..];
        Some(r[..r.find(']')?].to_owned())
    })
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ActionCache {
    /// "site\ngoal" → steps (finish answer last).
    entries: HashMap<String, (Vec<CachedStep>, String)>,
}

fn key(site: &str, goal: &str) -> String {
    let goal: String = goal
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    format!("{}\n{goal}", site.trim_start_matches("www."))
}

impl ActionCache {
    pub fn load(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::write(
            path,
            serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?,
        )
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn forget(&mut self, site: &str, goal: &str) {
        self.entries.remove(&key(site, goal));
    }
}

/// Outcome of a cached run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// Replayed from the cache: no model calls.
    Replayed,
    /// The model ran (cache miss or self-heal); the cache was updated.
    Model,
}

/// Like [`crate::run::run`] for Agent mode, with the action cache.
pub fn run_cached(
    llm: &mut dyn Llm,
    host: &mut dyn Host,
    goal: &str,
    history: &[(String, String)],
    cache: &mut ActionCache,
) -> Result<(String, Source), String> {
    let obs = host.observe()?;
    let site = host_of(&obs.url).unwrap_or("").to_owned();
    let k = key(&site, goal);
    if let Some((steps, answer)) = cache.entries.get(&k).cloned() {
        host.event(&AgentEvent::Note {
            text: format!("Replaying {} cached steps (no model calls)", steps.len()),
        });
        match replay(host, goal, obs.clone(), &steps) {
            Ok(()) => {
                host.event(&AgentEvent::Done {
                    answer: answer.clone(),
                });
                return Ok((answer, Source::Replayed));
            }
            Err(e) => {
                host.event(&AgentEvent::Note {
                    text: format!("Cached steps no longer match ({e}); asking the model"),
                });
                cache.entries.remove(&k);
            }
        }
    }
    let start = host.observe()?;
    let mut rec = Vec::new();
    let answer = act(llm, host, goal, start, history, Some(&mut rec))?;
    if !rec.is_empty() {
        cache.entries.insert(k, (rec, answer.clone()));
    }
    let _ = Mode::Act;
    Ok((answer, Source::Model))
}

fn replay(
    host: &mut dyn Host,
    goal: &str,
    mut obs: Observation,
    steps: &[CachedStep],
) -> Result<(), String> {
    let mut policy = Policy::new(goal, host_of(&obs.url));
    for (i, s) in steps.iter().enumerate() {
        if host.cancelled() {
            return Err("stopped".into());
        }
        let mut input = s.input.clone();
        if let Some(desc) = &s.element {
            let r = find_ref(&obs, desc)
                .ok_or_else(|| format!("step {} element {desc:?} not found", i + 1))?;
            if let Some(o) = input.as_object_mut() {
                o.insert("ref".into(), Value::String(r));
            }
        }
        step(host, &mut policy, &obs, &s.tool, &input)
            .map_err(|e| format!("step {}: {e}", i + 1))?;
        host.wait_settled();
        obs = host.observe()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::{Action, Outcome};
    use crate::snapshot::Snapshot;
    use dsurf_llm::Scripted;
    use serde_json::json;

    struct H {
        refs_shift: i64,
        performed: Vec<Action>,
    }

    impl Host for H {
        fn observe(&mut self) -> Result<Observation, String> {
            // Refs change between visits; descriptions stay.
            let a = 1 + self.refs_shift;
            Ok(Observation {
                url: "https://shop.test/".into(),
                title: "t".into(),
                snapshot: Snapshot {
                    text: format!(
                        "- searchbox \"Search\" [ref=e{a}]\n- button \"Go\" [ref=e{}]",
                        a + 1
                    ),
                    refs: [(format!("e{a}"), 10), (format!("e{}", a + 1), 11)]
                        .into_iter()
                        .collect(),
                },
            })
        }
        fn perform(&mut self, a: &Action) -> Result<Outcome, String> {
            self.performed.push(a.clone());
            Ok(Outcome::default())
        }
        fn navigate(&mut self, _u: &str) -> Result<(), String> {
            Ok(())
        }
        fn back(&mut self) -> Result<(), String> {
            Ok(())
        }
        fn wait_settled(&mut self) {}
        fn approve(&mut self, _w: &str) -> bool {
            false
        }
        fn event(&mut self, _e: &AgentEvent) {}
        fn cancelled(&self) -> bool {
            false
        }
    }

    fn tool(name: &str, input: Value) -> Value {
        json!({"model": "m", "stop_reason": "tool_use", "usage": {}, "content": [{"type": "tool_use", "id": "t", "name": name, "input": input}]})
    }

    #[test]
    fn second_run_replays_without_model_calls() {
        let mut cache = ActionCache::default();
        let mut llm = Scripted::default();
        llm.replies.push_back(tool(
            "type",
            json!({"ref": "e1", "text": "socks", "submit": false}),
        ));
        llm.replies.push_back(tool("click", json!({"ref": "e2"})));
        llm.replies
            .push_back(tool("finish", json!({"answer": "searched"})));
        let mut h = H {
            refs_shift: 0,
            performed: vec![],
        };
        let (a, src) = run_cached(&mut llm, &mut h, "Search socks", &[], &mut cache).unwrap();
        assert_eq!((a.as_str(), src), ("searched", Source::Model));
        assert_eq!(cache.len(), 1);

        // Refs moved (e5/e6); the model would fail if called (script empty).
        let mut llm2 = Scripted::default();
        let mut h2 = H {
            refs_shift: 4,
            performed: vec![],
        };
        let (a2, src2) =
            run_cached(&mut llm2, &mut h2, "  search   SOCKS ", &[], &mut cache).unwrap();
        assert_eq!((a2.as_str(), src2), ("searched", Source::Replayed));
        assert!(llm2.seen.is_empty(), "no model calls on replay");
        assert_eq!(h2.performed.len(), 2);
        let cached_type = &h2.performed[0];
        assert!(matches!(cached_type, Action::Type { backend: 10, text, .. } if text == "socks"));
    }

    #[test]
    fn stale_cache_self_heals_through_the_model() {
        let mut cache = ActionCache::default();
        cache.entries.insert(
            key("shop.test", "buy"),
            (
                vec![CachedStep {
                    tool: "click".into(),
                    element: Some("button \"Gone\"".into()),
                    input: json!({}),
                }],
                "x".into(),
            ),
        );
        let mut llm = Scripted::default();
        llm.replies.push_back(tool("click", json!({"ref": "e2"})));
        llm.replies
            .push_back(tool("finish", json!({"answer": "healed"})));
        let mut h = H {
            refs_shift: 0,
            performed: vec![],
        };
        let (a, src) = run_cached(&mut llm, &mut h, "buy", &[], &mut cache).unwrap();
        assert_eq!((a.as_str(), src), ("healed", Source::Model));
        assert_eq!(
            cache.entries[&key("shop.test", "buy")].0[0]
                .element
                .as_deref(),
            Some("button \"Go\"")
        );
    }

    #[test]
    fn describe_strips_ref() {
        assert_eq!(
            describe("  - textbox \"Email\" [ref=e4] [value=\"a\"]"),
            "textbox \"Email\" [value=\"a\"]"
        );
    }
}
