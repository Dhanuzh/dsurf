//! Runs agent tasks on a worker thread. The worker never touches the web view: each
//! browser operation is posted to the UI thread as an [`Op`] and the worker
//! blocks on a channel for the answer, so the UI thread stays free.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use dsurf_agent::actions::{self, Action, Outcome};
use dsurf_agent::run::{AgentEvent, Host, Mode, Observation};
use dsurf_engine::{TabId, WindowId};
use serde_json::Value;

/// How long the user has to answer an approval before it counts as "no".
const APPROVAL_TIMEOUT: Duration = Duration::from_secs(300);
/// How long a question from the agent waits for an answer.
const QUESTION_TIMEOUT: Duration = Duration::from_secs(1800);
const CDP_TIMEOUT: Duration = Duration::from_secs(20);

/// A request from the worker to the UI thread.
pub enum Op {
    /// Show the space of a code folder; answers its name.
    ProjectOpen {
        folder: String,
        /// The terminal's dcode-ai session there ("" = none).
        session: String,
        reply: Sender<Option<String>>,
    },
    /// A terminal's dcode-ai asks the user; shown here too.
    ClientApproval {
        id: String,
        who: String,
        why: String,
        reply: Sender<bool>,
    },
    /// Windows Hello answered for a locked space.
    SpaceAnswer {
        window: WindowId,
        space: u32,
        toggle: bool,
        answer: crate::browser::space_lock::Answer,
    },
    /// That question was answered elsewhere.
    ClientApprovalOver {
        id: String,
    },
    /// Console errors and failed requests of a local site.
    Problems {
        tab: TabId,
        reply: Sender<Option<String>>,
    },
    /// Show local addresses next to each other; answers how many.
    Attempts {
        urls: Vec<String>,
        reply: Sender<usize>,
    },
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
    /// The agent asks the user a question with choices (agent panel).
    Question {
        window: WindowId,
        question: Value,
        reply: Sender<Option<Value>>,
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
    /// The bookmarks strip is open: close it once the pointer has left
    /// (its own mouseleave does not always fire across web views).
    TopbarCheck {
        window: WindowId,
    },
    /// Draw the error count of a local page again.
    DevCount {
        tab: TabId,
    },
    /// A minute after a download finished: drop it from the sidebar.
    DownloadsTidy,
    /// Tell the user something went wrong (a file was not saved).
    Warn {
        text: String,
    },
    /// The weekly backup ended: the files saved, or why not.
    BackupDone {
        result: Result<usize, String>,
    },
    /// Which pages the notes of a profile belong to (see `page_notes`).
    NoteIndex {
        key: String,
        index: crate::browser::NoteIndex,
    },
    /// A newer dsurf was downloaded and checked in the background.
    UpdateReady {
        version: String,
        path: String,
        notes: String,
    },
    /// A Chrome Web Store package was downloaded, verified and unpacked
    /// (the folder), or failed.
    ExtPackage {
        window: WindowId,
        key: String,
        result: Result<String, String>,
        /// A background update: no messages.
        quiet: bool,
    },
    /// Time to look for newer versions of Web Store extensions.
    ExtCheck,
    /// Search-engine suggestions for what is being typed.
    WebSuggest {
        window: WindowId,
        q: String,
        list: Vec<String>,
        /// For the command bar (else the Start page).
        float: bool,
    },
    /// Time to fetch subscribed calendars again.
    CalendarRefresh,
    /// A subscribed calendar fetched (ICS text) or failed.
    CalendarFetched {
        key: String,
        id: String,
        result: Result<String, String>,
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

/// Runs whose last approval was "Always allow": (window, background task
/// id or `None`); read once by the run.
/// A task is known by its id alone (it runs in the agent window).
static ALWAYS: std::sync::Mutex<Vec<(Option<WindowId>, Option<u64>)>> =
    std::sync::Mutex::new(Vec::new());

fn always_key(window: WindowId, task: Option<u64>) -> (Option<WindowId>, Option<u64>) {
    (task.is_none().then_some(window), task)
}

/// The user picked "Always allow" on a run's approval card.
pub(crate) fn always_set(window: WindowId, task: Option<u64>) {
    let key = always_key(window, task);
    let mut a = ALWAYS.lock().unwrap_or_else(|e| e.into_inner());
    if !a.contains(&key) {
        a.push(key);
    }
}

/// Whether the run's last approval was "Always allow" (and forget it).
fn always_take(window: WindowId, task: Option<u64>) -> bool {
    let key = always_key(window, task);
    let mut a = ALWAYS.lock().unwrap_or_else(|e| e.into_inner());
    let had = a.contains(&key);
    a.retain(|k| *k != key);
    had
}

pub(crate) fn post(op: Op) {
    dsurf_engine_tauri::post_ui(move || crate::browser::on_op(op));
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
    // What the user asked the agent to remember comes first (the model
    // sees at most four earlier turns).
    let with_memory: Vec<(String, String)>;
    let history = match crate::skills::memory_turn() {
        Some(m) => {
            with_memory = std::iter::once(m)
                .chain(history.iter().rev().take(3).rev().cloned())
                .collect();
            &with_memory[..]
        }
        None => history,
    };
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

/// Runs the user paused: (window, background task id or `None` for the
/// panel's run).
static PAUSED: Mutex<Vec<(WindowId, Option<u64>)>> = Mutex::new(Vec::new());

/// Pause or resume a run. A paused run stops before its next step.
pub fn set_paused(window: WindowId, task: Option<u64>, paused: bool) {
    if let Ok(mut p) = PAUSED.lock() {
        p.retain(|k| *k != (window, task));
        if paused {
            p.push((window, task));
        }
    }
}

pub fn is_paused(window: WindowId, task: Option<u64>) -> bool {
    PAUSED.lock().is_ok_and(|p| p.contains(&(window, task)))
}

/// Use a model on this computer if one is running (Ollama, LM Studio). A
/// question about a page then costs nothing and stays here. dcode-ai keeps
/// its own choice.
fn prefer_local(settings: &mut dsurf_llm::Settings) {
    if settings.uses_dcode() || !settings.provider().needs_key {
        return;
    }
    for (id, port) in [("ollama", 11434), ("lmstudio", 1234)] {
        // Nobody there is the usual case: find that out quickly.
        let at = std::net::SocketAddr::from(([127, 0, 0, 1], port));
        if std::net::TcpStream::connect_timeout(&at, Duration::from_millis(150)).is_err() {
            continue;
        }
        let local = dsurf_llm::Settings {
            provider: Some(id.to_owned()),
            ..Default::default()
        };
        if let Some(model) = dsurf_llm::list_models(&local)
            .ok()
            .and_then(|m| m.into_iter().next())
        {
            *settings = dsurf_llm::Settings {
                model: Some(model),
                ..local
            };
            return;
        }
    }
}

/// Start a task in a background thread.
// One call site per task kind; a parameter struct would only rename these.
#[allow(clippy::too_many_arguments)]
pub fn spawn(
    window: WindowId,
    tab: TabId,
    goal: String,
    mode: Mode,
    mut settings: dsurf_llm::Settings,
    cancel: Arc<AtomicBool>,
    history: Vec<(String, String)>,
    task: Option<u64>,
) {
    let _ = std::thread::Builder::new()
        .name("dsurf-agent".into())
        .spawn(move || {
            if matches!(mode, Mode::Ask) && crate::prefs::with(|p| p.local_first) {
                prefer_local(&mut settings);
            }
            let critic: Option<Box<dyn dsurf_llm::Llm>> =
                if std::env::var_os("DSURF_AGENT_SCRIPT").is_some() {
                    None
                } else {
                    // Claude: a small fast model; other providers: the same
                    // model the run uses.
                    let cs = if settings.provider().id == "anthropic" {
                        settings.with_model(CRITIC_MODEL)
                    } else {
                        settings.clone()
                    };
                    dsurf_llm::connect(&cs).ok()
                };
            let mut host = WorkerHost {
                window,
                tab,
                cancel,
                task,
                critic,
                budget: settings
                    .budget_cents
                    .filter(|c| *c > 0)
                    .map(|c| f64::from(c) / 100.0),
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
                None => match dsurf_llm::connect(&settings) {
                    Ok(mut llm) => run_task(llm.as_mut(), &mut host, &goal, mode, &history),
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
    /// Most a run may cost (US dollars).
    budget: Option<f64>,
}

impl WorkerHost {
    /// A progress line in the run's log (panel steps, task details).
    fn note(&self, text: &str) {
        post(Op::Event {
            window: self.window,
            task: self.task,
            event: serde_json::to_value(AgentEvent::Note {
                text: text.to_owned(),
            })
            .unwrap_or(Value::Null),
        });
    }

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
    fn budget_usd(&self) -> Option<f64> {
        self.budget
    }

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
        let page = self.state().map(|s| s.0).unwrap_or_default();
        let this = &*self;
        let mut cdp = |method: &str, params: Value| this.cdp(method, params);
        let r = actions::perform(&mut cdp, action).map_err(|e| e.to_string());
        crate::agent_log::record(
            "dsurf agent",
            &crate::agent_log::site_of(&page),
            &crate::agent_log::describe(action, ""),
            r.as_ref().map_or_else(String::as_str, |_| "done"),
        );
        r
    }

    fn navigate(&mut self, url: &str) -> Result<(), String> {
        let (tab, url) = (self.tab, url.to_owned());
        let site = crate::agent_log::site_of(&url);
        let what = format!("open {url}");
        let r = ask(|reply| Op::Navigate { tab, url, reply }, CDP_TIMEOUT)
            .unwrap_or_else(|| Err("browser did not answer".into()));
        crate::agent_log::record(
            "dsurf agent",
            &site,
            &what,
            r.as_ref().map_or_else(String::as_str, |()| "done"),
        );
        r
    }

    fn back(&mut self) -> Result<(), String> {
        let tab = self.tab;
        ask(|reply| Op::Back { tab, reply }, CDP_TIMEOUT)
            .unwrap_or_else(|| Err("browser did not answer".into()))
    }

    fn wait_settled(&mut self) {
        // Give a click time to start a navigation, then wait for the load to
        // finish and the page to stay quiet briefly.
        std::thread::sleep(Duration::from_millis(250));
        let start = Instant::now();
        let mut loaded = false;
        while start.elapsed() < Duration::from_secs(15) {
            match self.state() {
                Some((_, _, false)) | None => break,
                _ => {
                    loaded = true;
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        }
        // A page that just loaded gets a moment to finish its own scripts.
        std::thread::sleep(Duration::from_millis(if loaded { 300 } else { 150 }));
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

    fn approve_or_always(&mut self, why: &str) -> Option<bool> {
        always_take(self.window, self.task);
        let allowed = self.approve(why);
        let always = always_take(self.window, self.task);
        allowed.then_some(always)
    }

    fn question(&mut self, question: &Value) -> Option<Value> {
        // Background tasks have no one watching: the agent's suggestion.
        if self.task.is_some() {
            self.note("Asked a question; going with its suggested answer");
            return None;
        }
        let (window, question) = (self.window, question.clone());
        ask(
            |reply| Op::Question {
                window,
                question,
                reply,
            },
            QUESTION_TIMEOUT,
        )
        .flatten()
    }

    fn event(&mut self, event: &AgentEvent) {
        post(Op::Event {
            window: self.window,
            task: self.task,
            event: serde_json::to_value(event).unwrap_or(Value::Null),
        });
    }

    fn cancelled(&self) -> bool {
        // A paused run waits here, between steps, until resumed or stopped.
        let mut announced = false;
        while is_paused(self.window, self.task) && !self.cancel.load(Ordering::SeqCst) {
            if !announced {
                announced = true;
                self.note("Paused by you");
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        if announced && !self.cancel.load(Ordering::SeqCst) {
            self.note("Resumed");
        }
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
