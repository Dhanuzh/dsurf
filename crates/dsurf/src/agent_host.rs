//! Runs agent tasks on a worker thread. The worker never touches CEF: each
//! browser operation is posted to the UI thread as an [`Op`] and the worker
//! blocks on a channel for the answer, so the UI thread stays free.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cef::*;
use dsurf_agent::actions::{self, Action, Outcome};
use dsurf_agent::run::{AgentEvent, Host, Mode, Observation};
use dsurf_engine::{TabId, WindowId};
use serde_json::Value;

/// How long the user has to answer an approval before it counts as "no".
const APPROVAL_TIMEOUT: Duration = Duration::from_secs(300);
const CDP_TIMEOUT: Duration = Duration::from_secs(20);

/// A request from the worker to the UI thread.
pub enum Op {
    Cdp {
        tab: TabId,
        method: String,
        params: Value,
        reply: Sender<Result<Value, String>>,
    },
    Navigate {
        tab: TabId,
        url: String,
        reply: Sender<Result<(), String>>,
    },
    Back {
        tab: TabId,
        reply: Sender<Result<(), String>>,
    },
    /// (url, title, loading)
    State {
        tab: TabId,
        reply: Sender<Option<(String, String, bool)>>,
    },
    Approve {
        window: WindowId,
        task: Option<u64>,
        why: String,
        reply: Sender<bool>,
    },
    Event {
        window: WindowId,
        task: Option<u64>,
        event: Value,
    },
    Finished {
        window: WindowId,
        task: Option<u64>,
        ok: bool,
    },
    /// Live-folder feed fetched (or failed).
    FeedItems {
        folder: u32,
        items: Vec<(String, String)>,
    },
    /// An MCP client wants in (doorbell).
    Doorbell {
        client: String,
        /// Executable of the client process, when it could be determined.
        exe: Option<String>,
        reply: Sender<bool>,
    },
    /// Open a tab in the agent window (created on first use).
    McpOpen {
        url: String,
        reply: Sender<Result<TabId, String>>,
    },
    /// Agent window tabs: (id, url, title).
    McpList {
        reply: Sender<Vec<(TabId, String, String)>>,
    },
    McpClose {
        tab: TabId,
    },
    /// Approval asked in the agent window.
    McpApprove {
        why: String,
        reply: Sender<bool>,
    },
    /// Forward a tab's DevTools events to `sink` (until it hangs up).
    CdpEvents {
        tab: TabId,
        sink: Sender<(TabId, String, Value)>,
    },
    /// The tab the user is looking at in their own window: (id, url, title).
    UserTab {
        reply: Sender<Option<(TabId, String, String)>>,
    },
    /// Bring a tab to the front of its window.
    Activate {
        tab: TabId,
    },
    /// Leave the message loop (dev `--exec-agent` finished).
    Quit,
    /// Approval shown in the user's window (sidebar), for actions on the
    /// user's own tabs.
    UserApprove {
        why: String,
        reply: Sender<bool>,
    },
}

wrap_task! {
    struct OpTask {
        op: Arc<Mutex<Option<Op>>>,
    }

    impl Task {
        fn execute(&self) {
            if let Some(op) = self.op.lock().expect("op").take() {
                crate::browser::on_op(op);
            }
        }
    }
}

pub(crate) fn post(op: Op) {
    let mut task = OpTask::new(Arc::new(Mutex::new(Some(op))));
    post_task(ThreadId::UI, Some(&mut task));
}

pub(crate) fn ask<T>(make: impl FnOnce(Sender<T>) -> Op, timeout: Duration) -> Option<T> {
    let (tx, rx): (Sender<T>, Receiver<T>) = channel();
    post(make(tx));
    rx.recv_timeout(timeout).ok()
}

/// `<profile>/mcp-servers.json`: outside MCP servers the agent may use.
pub static MCP_CONFIG: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
/// Running outside MCP servers, shared by agent threads.
static HUB: Mutex<Option<dsurf_mcp::client::Hub>> = Mutex::new(None);

fn with_hub<R>(f: impl FnOnce(&mut dsurf_mcp::client::Hub) -> R) -> Option<R> {
    let path = MCP_CONFIG.get()?;
    if !path.exists() {
        return None;
    }
    let mut slot = HUB.lock().ok()?;
    let hub = slot
        .get_or_insert_with(|| dsurf_mcp::client::Hub::new(dsurf_mcp::client::Config::load(path)));
    Some(f(hub))
}

/// Where the action cache is stored (set by the shell at startup).
pub static CACHE_PATH: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
/// The action cache, shared by all agent threads.
static CACHE: Mutex<Option<dsurf_agent::cache::ActionCache>> = Mutex::new(None);

/// Ask: plain run. Agent: through the action cache (replay with no model
/// calls when this site+goal succeeded before).
fn run_task(
    llm: &mut dyn dsurf_llm::Llm,
    host: &mut WorkerHost,
    goal: &str,
    mode: Mode,
    history: &[(String, String)],
) -> Result<String, String> {
    if mode == Mode::Ask {
        return dsurf_agent::run::run(llm, host, goal, mode, history);
    }
    let mut cache = {
        let mut slot = CACHE.lock().expect("cache");
        slot.get_or_insert_with(|| {
            CACHE_PATH
                .get()
                .map(|p| dsurf_agent::cache::ActionCache::load(p))
                .unwrap_or_default()
        })
        .clone()
    };
    let result = dsurf_agent::cache::run_cached(llm, host, goal, history, &mut cache);
    if result.is_ok() {
        if let Some(p) = CACHE_PATH.get() {
            let _ = cache.save(p);
        }
        *CACHE.lock().expect("cache") = Some(cache);
    }
    result.map(|(answer, _)| answer)
}

/// Start a task in a background thread.
// One call site per task kind; a parameter struct would only rename these.
#[allow(clippy::too_many_arguments)]
pub fn spawn(
    window: WindowId,
    tab: TabId,
    goal: String,
    mode: Mode,
    settings: dsurf_llm::Settings,
    cancel: Arc<AtomicBool>,
    history: Vec<(String, String)>,
    task: Option<u64>,
) {
    let _ = std::thread::Builder::new()
        .name("dsurf-agent".into())
        .spawn(move || {
            let critic: Option<Box<dyn dsurf_llm::Llm>> =
                if std::env::var_os("DSURF_AGENT_SCRIPT").is_some() {
                    None
                } else {
                    let mut cs = settings.clone();
                    cs.model = Some(CRITIC_MODEL.to_owned());
                    dsurf_llm::Claude::new(&cs)
                        .ok()
                        .map(|c| Box::new(c) as Box<dyn dsurf_llm::Llm>)
                };
            let mut host = WorkerHost {
                window,
                tab,
                cancel,
                task,
                critic,
            };
            // Offline tests: a JSON array of scripted model replies.
            let scripted = std::env::var_os("DSURF_AGENT_SCRIPT")
                .and_then(|p| std::fs::read(p).ok())
                .and_then(|b| serde_json::from_slice::<Vec<Value>>(&b).ok());
            let result = match scripted {
                // dcode-ai runs the turn (its own model and browser tool).
                None if settings.uses_dcode() => {
                    let page = ask(|reply| Op::State { tab, reply }, Duration::from_secs(5))
                        .flatten()
                        .map(|(u, t, _)| (u, t))
                        .unwrap_or_default();
                    let cancel = Arc::clone(&host.cancel);
                    crate::acp::run(window, &goal, mode, &settings, page, &mut host, &cancel)
                        .inspect(|answer: &String| {
                            host.event(&AgentEvent::Done {
                                answer: answer.clone(),
                            });
                        })
                }
                Some(replies) => {
                    let mut llm = dsurf_llm::Scripted {
                        replies: replies.into(),
                        ..Default::default()
                    };
                    run_task(&mut llm, &mut host, &goal, mode, &history)
                }
                None => match dsurf_llm::Claude::new(&settings) {
                    Ok(mut llm) => run_task(&mut llm, &mut host, &goal, mode, &history),
                    Err(e) => Err(e.to_string()),
                },
            };
            let ok = result.is_ok();
            if let Err(e) = result {
                host.event(&AgentEvent::Error { text: e });
            }
            post(Op::Finished { window, task, ok });
        });
}

/// Model used by the metadata-only critic.
const CRITIC_MODEL: &str = "claude-haiku-5-5";
const CRITIC_SYSTEM: &str = "You review actions a browser agent is about to take for the user. You see only the user's goal and a one-line description of the action, never page content. Reply with exactly one line: ALLOW, or BLOCK: <short reason>. Block when the action does not plausibly serve the goal, would send personal data somewhere unexpected, spends money, deletes data, or posts/sends something the goal did not ask for.";

struct WorkerHost {
    window: WindowId,
    tab: TabId,
    /// Second model for the critic (None in offline tests / without a key).
    critic: Option<Box<dyn dsurf_llm::Llm>>,
    /// Background task id (None = the window's foreground chat).
    task: Option<u64>,
    cancel: Arc<AtomicBool>,
}

impl WorkerHost {
    fn cdp(&self, method: &str, params: Value) -> Result<Value, String> {
        let tab = self.tab;
        let method = method.to_owned();
        ask(
            |reply| Op::Cdp {
                tab,
                method,
                params,
                reply,
            },
            CDP_TIMEOUT,
        )
        .unwrap_or_else(|| Err("browser did not answer".into()))
    }

    fn state(&self) -> Option<(String, String, bool)> {
        let tab = self.tab;
        ask(|reply| Op::State { tab, reply }, CDP_TIMEOUT).flatten()
    }
}

impl Host for WorkerHost {
    fn observe(&mut self) -> Result<Observation, String> {
        let (url, title, _) = self.state().ok_or("the agent's tab is gone")?;
        let tree = self.cdp("Accessibility.getFullAXTree", serde_json::json!({}))?;
        Ok(Observation {
            url,
            title,
            snapshot: dsurf_agent::snapshot::snapshot(&tree),
        })
    }

    fn perform(&mut self, action: &Action) -> Result<Outcome, String> {
        let this = &*self;
        let mut cdp = |method: &str, params: Value| this.cdp(method, params);
        actions::perform(&mut cdp, action).map_err(|e| e.to_string())
    }

    fn navigate(&mut self, url: &str) -> Result<(), String> {
        let (tab, url) = (self.tab, url.to_owned());
        ask(|reply| Op::Navigate { tab, url, reply }, CDP_TIMEOUT)
            .unwrap_or_else(|| Err("browser did not answer".into()))
    }

    fn back(&mut self) -> Result<(), String> {
        let tab = self.tab;
        ask(|reply| Op::Back { tab, reply }, CDP_TIMEOUT)
            .unwrap_or_else(|| Err("browser did not answer".into()))
    }

    fn wait_settled(&mut self) {
        // Give a click time to start a navigation, then wait for the load to
        // finish and the page to stay quiet briefly.
        std::thread::sleep(Duration::from_millis(400));
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(15) {
            match self.state() {
                Some((_, _, false)) | None => break,
                _ => std::thread::sleep(Duration::from_millis(150)),
            }
        }
        std::thread::sleep(Duration::from_millis(300));
    }

    fn approve(&mut self, why: &str) -> bool {
        let (window, why) = (self.window, why.to_owned());
        let task = self.task;
        ask(
            |reply| Op::Approve {
                window,
                task,
                why,
                reply,
            },
            APPROVAL_TIMEOUT,
        )
        .unwrap_or(false)
    }

    fn event(&mut self, event: &AgentEvent) {
        post(Op::Event {
            window: self.window,
            task: self.task,
            event: serde_json::to_value(event).unwrap_or(Value::Null),
        });
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    fn fill_login(&mut self, site: &str, user_field: i64, pass_field: i64) -> Result<(), String> {
        let Some(saved_user) = crate::vault::username(site) else {
            return Err(format!(
                "no saved login for {site}; the user can add one with \"Save a login for this site\""
            ));
        };
        if !self.approve(&format!("Fill your saved login ({saved_user}) on {site}")) {
            return Err("the user declined".into());
        }
        let (user, pass) = crate::vault::get(site).ok_or("saved login unavailable")?;
        let this = &*self;
        let mut cdp = |method: &str, params: Value| this.cdp(method, params);
        actions::perform(
            &mut cdp,
            &Action::Type {
                backend: user_field,
                text: user,
                clear: true,
                submit: false,
            },
        )
        .map_err(|e| e.to_string())?;
        actions::perform(
            &mut cdp,
            &Action::Type {
                backend: pass_field,
                text: pass,
                clear: true,
                submit: false,
            },
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn extra_tools(&mut self) -> Vec<Value> {
        with_hub(dsurf_mcp::client::Hub::tools).unwrap_or_default()
    }

    fn call_extra(&mut self, name: &str, input: &Value) -> Result<String, String> {
        with_hub(|hub| {
            let (server, tool) = hub
                .resolve(name)
                .ok_or_else(|| format!("unknown outside tool {name}"))?;
            let (text, is_error) = hub.call(&server, &tool, input.clone())?;
            if is_error { Err(text) } else { Ok(text) }
        })
        .unwrap_or_else(|| Err("no outside tools configured".into()))
    }

    fn review(&mut self, goal: &str, action: &str) -> Option<String> {
        let critic = self.critic.as_mut()?;
        let msg = serde_json::json!([{"role": "user", "content": format!("Goal: {goal}\nProposed action: {action}")}]);
        let msgs: Vec<Value> = msg.as_array().cloned().unwrap_or_default();
        // A critic failure never blocks: the browser rules still apply.
        let reply = critic
            .complete(CRITIC_SYSTEM, &[], &msgs, dsurf_llm::Effort::Low)
            .ok()?;
        let text = reply.text();
        let line = text.trim();
        if line.to_ascii_uppercase().starts_with("BLOCK") {
            let reason = line
                .split_once(':')
                .map_or("no reason given", |(_, r)| r.trim());
            self.event(&AgentEvent::Note {
                text: format!("Safety reviewer: {reason}"),
            });
            Some(reason.chars().take(200).collect())
        } else {
            None
        }
    }
}
