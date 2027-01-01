//! Control socket for MCP clients (PLAN.md §5.3).
//!
//! Each connection gets its own thread. Nothing is answered until the user
//! lets the client in (doorbell prompt in the sidebar). Clients only see and
//! drive tabs of the agent window, which uses the isolated agent profile.

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use dsurf_agent::actions::{self, Action};
use dsurf_agent::run::{Observation, untrusted};
use dsurf_agent::snapshot::Snapshot;
use dsurf_engine::TabId;
use interprocess::local_socket::{ListenerOptions, Stream, prelude::*};
use serde_json::{Value, json};

use crate::agent_host::{Op, ask};
use crate::log;

const DOORBELL_TIMEOUT: Duration = Duration::from_secs(120);
const OP_TIMEOUT: Duration = Duration::from_secs(20);
/// CDP over the stream: long enough for `Runtime.evaluate` with promises.
const CDP_TIMEOUT: Duration = Duration::from_secs(35);

/// Start listening (background thread). Errors are logged, not fatal.
pub fn start() {
    let _ = std::thread::Builder::new()
        .name("dsurf-control".into())
        .spawn(|| {
            if let Err(e) = listen() {
                log(&format!("dsurf control: not listening: {e}"));
            }
        });
}

fn listen() -> std::io::Result<()> {
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::PermissionsExt;
        let path = dsurf_mcp::socket_path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
        }
        // A previous run's socket: remove it if nobody answers on it.
        if path.exists() && Stream::connect(dsurf_mcp::socket_name()?).is_err() {
            let _ = std::fs::remove_file(&path);
        }
    }
    let options = ListenerOptions::new().name(dsurf_mcp::socket_name()?);
    // Windows: protected DACL granting access to the pipe's owner only (the
    // default pipe DACL also lets Everyone read).
    #[cfg(windows)]
    let options = {
        use interprocess::os::windows::local_socket::ListenerOptionsExt;
        use interprocess::os::windows::security_descriptor::SecurityDescriptor;
        let sddl = widestring::U16CString::from_str("D:P(A;;GA;;;OW)")
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        options.security_descriptor(SecurityDescriptor::deserialize(&sddl)?)
    };
    let listener = options.create_sync()?;
    log("dsurf control: listening for MCP clients");
    for conn in listener.incoming() {
        match conn {
            Ok(stream) => {
                let _ = std::thread::Builder::new()
                    .name("dsurf-control-conn".into())
                    .spawn(move || serve(stream));
            }
            Err(e) => log(&format!("dsurf control: accept failed: {e}")),
        }
    }
    Ok(())
}

/// Shared, line-atomic writer to the client.
type Writer = Arc<(Mutex<()>, Arc<Stream>)>;

fn write_line(w: &Writer, v: &Value) -> bool {
    let mut out = v.to_string();
    out.push('\n');
    let Ok(_g) = w.0.lock() else { return false };
    (&*w.1).write_all(out.as_bytes()).is_ok()
}

#[derive(Default)]
struct Conn {
    admitted: bool,
    /// Executable of the MCP client (the bridge's parent process), if known.
    exe: Option<String>,
    /// Latest snapshot per tab (refs are resolved against it).
    snapshots: HashMap<TabId, Observation>,
    /// Tabs this connection attached a CDP stream to (agent tabs, or the
    /// user's tab after they approved).
    cdp_tabs: Arc<Mutex<HashSet<TabId>>>,
    /// Event stream to the client (started on the first `cdp.attach`).
    events: Option<Sender<(TabId, String, Value)>>,
    writer: Option<Writer>,
    closed: Arc<AtomicBool>,
    /// Started by the agent panel: may use the user's current tab.
    trusted: bool,
    /// The client's self-reported name (action log).
    client: String,
}

fn serve(stream: Stream) {
    let exe = peer_parent_exe(&stream);
    let stream = Arc::new(stream);
    let writer: Writer = Arc::new((Mutex::new(()), stream.clone()));
    let mut reader = BufReader::new(&*stream);
    let closed = Arc::new(AtomicBool::new(false));
    let mut conn = Conn {
        exe,
        writer: Some(writer.clone()),
        closed: closed.clone(),
        ..Conn::default()
    };
    let mut line = String::new();
    // Questions this client put to the user.
    let mut asked: Vec<String> = Vec::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let Ok(req) = serde_json::from_str::<Value>(&line) else {
            break;
        };
        let id = req["id"].clone();
        let method = req["method"].as_str().unwrap_or("").to_owned();
        // CDP commands run concurrently (a page may wait on one while the
        // client acknowledges screencast frames with another).
        if method == "cdp.send" && conn.admitted && !crate::browser::ai_switch::off() {
            let tabs = conn.cdp_tabs.clone();
            let w = writer.clone();
            let params = req["params"].clone();
            let _ = std::thread::Builder::new()
                .name("dsurf-control-cdp".into())
                .spawn(move || {
                    let r = cdp_send(&tabs, &params);
                    write_line(&w, &reply_of(&id, &r));
                });
            continue;
        }
        // A question waits for the user; the client may take it back.
        if method == "approval.ask" && conn.admitted && !crate::browser::ai_switch::off() {
            let w = writer.clone();
            let (params, who) = (req["params"].clone(), conn.client.clone());
            if let Some(a) = params["id"].as_str() {
                asked.push(a.to_owned());
            }
            let _ = std::thread::Builder::new()
                .name("dsurf-control-ask".into())
                .spawn(move || {
                    write_line(&w, &reply_of(&id, &ask_user(&who, &params)));
                });
            continue;
        }
        let result = conn.handle(&method, &req["params"]);
        if !write_line(&writer, &reply_of(&id, &result)) {
            break;
        }
        if !conn.admitted {
            break; // refused at the door
        }
    }
    closed.store(true, Ordering::SeqCst);
    // Nobody waits for these answers any more.
    for id in asked {
        crate::agent_host::post(Op::ClientApprovalOver { id });
    }
}

/// Longest command shown for approval here. A longer one is asked only in
/// the terminal, where all of it can be read.
const MAX_ASK: usize = 1200;

/// A client's question to the user: `{allow}`, or an error when it was not
/// answered here.
fn ask_user(who: &str, p: &Value) -> Result<Value, String> {
    let id = p["id"].as_str().unwrap_or("").to_owned();
    let why = p["what"].as_str().unwrap_or("").to_owned();
    if id.is_empty() || why.trim().is_empty() || why.chars().count() > MAX_ASK {
        return Err("not shown in dsurf".into());
    }
    let who = format!("{who} in a terminal");
    ask(
        |reply| Op::ClientApproval {
            id,
            who,
            why,
            reply,
        },
        Duration::from_secs(300),
    )
    .map(|allow| json!({ "allow": allow }))
    .ok_or_else(|| "not answered in dsurf".into())
}

/// Control protocol version (clients send theirs as `protocol` in `hello`).
const PROTOCOL: u64 = 1;

/// The `hello` answer: a client that names a protocol learns this dsurf's
/// version and features; an older client gets the plain string it expects.
fn welcome(hello: &Value) -> Value {
    if hello.get("protocol").is_some_and(|v| !v.is_null()) {
        json!({
            "protocol": PROTOCOL,
            "version": env!("CARGO_PKG_VERSION"),
            "features": ["ping", "tab.closed", "loading.events", "project.open", "page.problems", "attempts.show", "approval.ask"],
        })
    } else {
        json!("welcome")
    }
}

fn reply_of(id: &Value, r: &Result<Value, String>) -> Value {
    match r {
        Ok(v) => json!({"id": id, "result": v}),
        Err(e) => json!({"id": id, "error": e}),
    }
}

/// One-time launch tokens: a client started by dsurf itself (e.g. dcode-ai
/// in the agent panel) is let in without the doorbell.
static TOKENS: Mutex<Vec<(String, bool)>> = Mutex::new(Vec::new());

/// A fresh token for a client dsurf launches (pass it as `DSURF_TOKEN`).
pub fn issue_token() -> String {
    issue(false)
}

/// A token for the agent panel's own dcode-ai: it may also work in the
/// user's current tab without a separate prompt (the user asked it to, in
/// the panel; risky steps still need approval).
pub fn issue_panel_token() -> String {
    issue(true)
}

fn issue(trusted: bool) -> String {
    let mut bytes = [0u8; 16];
    if getrandom::fill(&mut bytes).is_err() {
        return String::new(); // never matches: take_token ignores ""
    }
    let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    if let Ok(mut t) = TOKENS.lock() {
        t.push((token.clone(), trusted));
    }
    token
}

/// `Some(trusted)` for a valid token. Plain tokens work once; panel tokens
/// work until revoked (dcode-ai may reconnect while its session lives).
fn take_token(token: &str) -> Option<bool> {
    if token.is_empty() {
        return None;
    }
    let mut t = TOKENS.lock().ok()?;
    let i = t.iter().position(|(x, _)| x == token)?;
    if t[i].1 {
        return Some(true);
    }
    Some(t.remove(i).1)
}

/// Invalidate a token (its program exited).
pub fn revoke_token(token: &str) {
    if let Ok(mut t) = TOKENS.lock() {
        t.retain(|(x, _)| x != token);
    }
}

/// CDP methods a client may send. Whole domains that only act inside the
/// page; nothing that reaches cookies, other targets, the browser or files.
fn cdp_allowed(method: &str) -> Result<(), String> {
    let (domain, name) = method.split_once('.').unwrap_or((method, ""));
    let ok_domain = matches!(
        domain,
        "Page"
            | "Runtime"
            | "DOM"
            | "Input"
            | "Emulation"
            | "Log"
            | "Accessibility"
            | "Overlay"
            | "CSS"
            | "DOMSnapshot"
    );
    let blocked = matches!(
        method,
        "Page.setDownloadBehavior"
            | "Page.close"
            | "Page.crash"
            | "Page.addCompilationCache"
            | "Page.setInterceptFileChooserDialog"
    );
    if method == "Network.getAllCookies"
        || method == "Network.getCookies"
        || method == "Network.setCookies"
    {
        return Err("dsurf keeps sign-ins in its own profile; cookies are not available over the control socket".into());
    }
    if method == "Network.enable" || method == "Network.disable" {
        return Ok(());
    }
    if !ok_domain || blocked || name.is_empty() {
        return Err(format!(
            "{method} is not available over dsurf's control socket"
        ));
    }
    Ok(())
}

fn cdp_send(tabs: &Arc<Mutex<HashSet<TabId>>>, p: &Value) -> Result<Value, String> {
    let tab = p["tab"].as_u64().map(TabId).ok_or("missing tab")?;
    if !tabs.lock().is_ok_and(|t| t.contains(&tab)) {
        return Err(format!("attach to tab {} first (cdp.attach)", tab.0));
    }
    let method = p["method"].as_str().ok_or("missing method")?;
    cdp_allowed(method)?;
    if method == "Page.navigate" {
        let url = p["params"]["url"].as_str().unwrap_or("");
        if !(url.starts_with("https://") || url.starts_with("http://") || url == "about:blank") {
            return Err("only http(s) URLs".into());
        }
    }
    cdp_timeout(
        tab,
        method,
        p.get("params").cloned().unwrap_or(json!({})),
        CDP_TIMEOUT,
    )
}

fn op<T>(make: impl FnOnce(std::sync::mpsc::Sender<T>) -> Op) -> Result<T, String> {
    ask(make, OP_TIMEOUT).ok_or_else(|| "browser did not answer".to_owned())
}

/// Settings › AI Agent turned everything that uses AI off: tools too.
const AI_OFF: &str = "AI is turned off in dsurf (Settings › AI Agent)";

impl Conn {
    fn handle(&mut self, method: &str, p: &Value) -> Result<Value, String> {
        if crate::browser::ai_switch::off() {
            return Err(AI_OFF.into());
        }
        if !self.admitted {
            if method != "hello" {
                return Err("say hello first".into());
            }
            let client = p["client"]
                .as_str()
                .unwrap_or("unknown client")
                .chars()
                .take(80)
                .collect::<String>();
            let exe = self.exe.clone();
            self.client.clone_from(&client);
            if let Some(trusted) = p["token"].as_str().and_then(take_token) {
                self.admitted = true;
                self.trusted = trusted;
                return Ok(welcome(p));
            }
            let allowed = ask(
                |reply| Op::Doorbell {
                    client: client.clone(),
                    exe,
                    reply,
                },
                DOORBELL_TIMEOUT,
            )
            .unwrap_or(false);
            if !allowed {
                return Err(format!(
                    "the user did not allow {client:?} to control dsurf"
                ));
            }
            self.admitted = true;
            return Ok(welcome(p));
        }
        let tab = || {
            p["tab"]
                .as_u64()
                .map(TabId)
                .ok_or_else(|| "missing tab".to_owned())
        };
        let s = |k: &str| p[k].as_str().unwrap_or("").to_owned();
        // The panel's dcode-ai acts on pages through here: while the user
        // has paused it, its next page action waits (up to 30 minutes).
        if self.trusted && method.starts_with("page.") && method != "page.snapshot" {
            let started = std::time::Instant::now();
            while crate::acp::dcode_paused()
                && started.elapsed() < std::time::Duration::from_secs(1800)
            {
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
        }
        match method {
            "ping" => Ok(json!({})),
            // dcode-ai was opened in a code folder: show its space.
            "project.open" => {
                let name = op(|reply| Op::ProjectOpen {
                    folder: s("folder"),
                    session: s("session"),
                    reply,
                })?;
                let name = name.ok_or("dsurf cannot use that folder")?;
                Ok(json!({ "space": name }))
            }
            "page.problems" => {
                let tab = tab()?;
                if !self.cdp_tabs.lock().is_ok_and(|t| t.contains(&tab)) {
                    return Err(format!("attach to tab {} first (cdp.attach)", tab.0));
                }
                let report = op(|reply| Op::Problems { tab, reply })?;
                Ok(json!({ "report": report }))
            }
            // Attempts of the agent, each served on its own port.
            "attempts.show" => {
                let urls: Vec<String> = p["urls"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|u| u.as_str().map(str::to_owned))
                    .collect();
                let n = op(|reply| Op::Attempts { urls, reply })?;
                if n == 0 {
                    return Err("only addresses on this computer (localhost)".into());
                }
                Ok(json!({ "shown": n }))
            }
            "approval.over" => {
                crate::agent_host::post(Op::ClientApprovalOver { id: s("id") });
                Ok(json!({}))
            }
            "tabs.open" => {
                let url = s("url");
                self.site_gate(&url, &format!("open {url}"))?;
                let t = op(|reply| Op::McpOpen { url, reply })??;
                Ok(json!({"tab": t.0}))
            }
            "tabs.list" => {
                let tabs = op(|reply| Op::McpList { reply })?;
                let mut out: Vec<Value> = tabs
                    .iter()
                    .map(|(t, u, ti)| json!({"tab": t.0, "url": u, "title": ti}))
                    .collect();
                // The user's tab, if they let this client into it.
                if let Some((t, u, ti)) = op(|reply| Op::UserTab { reply })?
                    && self.cdp_tabs.lock().is_ok_and(|s| s.contains(&t))
                {
                    out.insert(0, json!({"tab": t.0, "url": u, "title": ti, "user": true}));
                }
                Ok(json!(out))
            }
            "tabs.user" => {
                // The user's current tab, for a client allowed to follow it.
                let (t, url, title) = op(|reply| Op::UserTab { reply })?.ok_or("no tab is open")?;
                if !self.trusted && !self.cdp_tabs.lock().is_ok_and(|s| s.contains(&t)) {
                    return Err("not allowed to see the user's tab".into());
                }
                Ok(json!({"tab": t.0, "url": url, "title": title}))
            }
            "tabs.activate" => {
                let tab = tab()?;
                if !self.cdp_tabs.lock().is_ok_and(|s| s.contains(&tab)) {
                    self.owned(tab)?;
                }
                crate::agent_host::post(Op::Activate { tab });
                Ok(json!("ok"))
            }
            "cdp.attach" => {
                let tab = if p["tab"] == "user" {
                    let (t, url, title) =
                        op(|reply| Op::UserTab { reply })?.ok_or("no tab is open")?;
                    if !self.trusted && !self.cdp_tabs.lock().is_ok_and(|s| s.contains(&t)) {
                        let who = p["client"].as_str().unwrap_or("An outside agent");
                        let why = format!(
                            "{who} wants to work in your tab \u{201c}{title}\u{201d} ({url}). It will see and act in that page."
                        );
                        if !ask(|reply| Op::UserApprove { why, reply }, DOORBELL_TIMEOUT)
                            .unwrap_or(false)
                        {
                            return Err("the user declined".into());
                        }
                    }
                    t
                } else {
                    let t = tab()?;
                    // Already granted to this connection (e.g. the user's
                    // tab, attached again by number), else an agent tab.
                    if self.cdp_tabs.lock().is_ok_and(|s| s.contains(&t)) {
                        t
                    } else {
                        self.owned(t)?
                    }
                };
                self.cdp_tabs.lock().map_err(|_| "lock")?.insert(tab);
                let sink = self.event_sink();
                crate::agent_host::post(Op::CdpEvents { tab, sink });
                let (url, title, _) = op(|reply| Op::State { tab, reply })?.unwrap_or_default();
                Ok(json!({"tab": tab.0, "url": url, "title": title}))
            }
            "tabs.close" => {
                let tab = self.owned(tab()?)?;
                crate::agent_host::post(Op::McpClose { tab });
                self.snapshots.remove(&tab);
                Ok(json!("closed"))
            }
            "page.navigate" => {
                let tab = self.owned(tab()?)?;
                let url = s("url");
                if !(url.starts_with("https://") || url.starts_with("http://")) {
                    return Err("only http(s) URLs".into());
                }
                self.site_gate(&url, &format!("open {url}"))?;
                op(|reply| Op::Navigate { tab, url, reply })??;
                Ok(json!("navigating; call browser_snapshot to see the page"))
            }
            "page.back" => {
                let tab = self.owned(tab()?)?;
                op(|reply| Op::Back { tab, reply })??;
                Ok(json!("went back"))
            }
            "page.snapshot" => {
                let tab = self.owned(tab()?)?;
                let (url, title, _) = op(|reply| Op::State { tab, reply })?.ok_or("tab is gone")?;
                let tree = cdp(tab, "Accessibility.getFullAXTree", json!({}))?;
                let obs = Observation {
                    url,
                    title,
                    snapshot: dsurf_agent::snapshot::snapshot(&tree),
                };
                let text = untrusted(&obs);
                self.snapshots.insert(tab, obs);
                Ok(json!(text))
            }
            "page.click" | "page.type" => {
                let tab = self.owned(tab()?)?;
                let r = s("ref");
                let obs = self.snapshots.get(&tab).ok_or("take a snapshot first")?;
                let node = obs
                    .snapshot
                    .backend_node(&r)
                    .ok_or_else(|| format!("unknown ref {r}"))?;
                let line = line_of(&obs.snapshot, &r);
                let page = obs.url.clone();
                let action = if method == "page.click" {
                    Action::Click { backend: node }
                } else {
                    let lower = line.to_ascii_lowercase();
                    if lower.contains("password") {
                        return Err("dsurf never lets automation type into password fields".into());
                    }
                    Action::Type {
                        backend: node,
                        text: s("text"),
                        clear: true,
                        submit: p["submit"].as_bool().unwrap_or(false),
                    }
                };
                let what = crate::agent_log::describe(&action, &line);
                // The user's per-site rule first, then the usual risk check.
                let ruled = self.site_gate(&page, &what)?;
                if !ruled
                    && method == "page.click"
                    && high_risk(&line)
                    && !approve(format!("{} wants to {what}", self.who()))?
                {
                    self.log(&page, &what, "declined");
                    return Err("the user declined".into());
                }
                let mut call = |m: &str, params: Value| cdp(tab, m, params);
                let r = actions::perform(&mut call, &action).map_err(|e| e.to_string());
                self.log(
                    &page,
                    &what,
                    r.as_ref().map_or_else(String::as_str, |_| "done"),
                );
                r?;
                Ok(json!("done; call browser_snapshot to see the result"))
            }
            "page.press" => {
                let tab = self.owned(tab()?)?;
                let action = Action::Press { key: s("key") };
                let what = crate::agent_log::describe(&action, "");
                let page = op(|reply| Op::State { tab, reply })?
                    .map(|x| x.0)
                    .unwrap_or_default();
                self.site_gate(&page, &what)?;
                let mut call = |m: &str, params: Value| cdp(tab, m, params);
                let r = actions::perform(&mut call, &action).map_err(|e| e.to_string());
                self.log(
                    &page,
                    &what,
                    r.as_ref().map_or_else(String::as_str, |_| "done"),
                );
                r?;
                Ok(json!("pressed"))
            }
            other => Err(format!("unknown method {other}")),
        }
    }

    /// The connection's event sender; starts the forwarding thread once.
    fn event_sink(&mut self) -> Sender<(TabId, String, Value)> {
        if let Some(tx) = &self.events {
            return tx.clone();
        }
        let (tx, rx) = std::sync::mpsc::channel::<(TabId, String, Value)>();
        let w = self.writer.clone();
        let closed = self.closed.clone();
        let _ = std::thread::Builder::new()
            .name("dsurf-control-events".into())
            .spawn(move || {
                let Some(w) = w else { return };
                while !closed.load(Ordering::SeqCst) {
                    match rx.recv_timeout(Duration::from_millis(500)) {
                        Ok((tab, method, params)) => {
                            let ev = if method == crate::browser::TAB_CLOSED {
                                json!({"method": "tab.closed", "params": {"tab": tab.0}})
                            } else {
                                json!({"method": "cdp.event", "params": {"tab": tab.0, "method": method, "params": params}})
                            };
                            if !write_line(&w, &ev) {
                                return;
                            }
                        }
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                        Err(_) => return,
                    }
                }
            });
        self.events = Some(tx.clone());
        tx
    }

    /// MCP clients may only touch agent-window tabs.
    fn who(&self) -> String {
        if self.client.is_empty() {
            "A connected tool".into()
        } else {
            self.client.clone()
        }
    }

    fn log(&self, url: &str, what: &str, result: &str) {
        crate::agent_log::record(&self.who(), &crate::agent_log::site_of(url), what, result);
    }

    /// The user's rule for `url`'s site: Err when blocked or declined;
    /// Ok(true) when the user already approved this action.
    fn site_gate(&self, url: &str, what: &str) -> Result<bool, String> {
        let site = crate::agent_log::site_of(url);
        if site.is_empty() {
            return Ok(false);
        }
        match dsurf_agent::safety::rule_verdict(&site, what) {
            Some(dsurf_agent::safety::Verdict::Deny(why)) => {
                self.log(url, what, "blocked");
                Err(why)
            }
            Some(dsurf_agent::safety::Verdict::Ask(why)) => {
                if approve(format!("{} wants to {why}", self.who()))? {
                    Ok(true)
                } else {
                    self.log(url, what, "declined");
                    Err("the user declined".into())
                }
            }
            _ => Ok(false),
        }
    }

    fn owned(&self, tab: TabId) -> Result<TabId, String> {
        let tabs = op(|reply| Op::McpList { reply })?;
        if tabs.iter().any(|(t, _, _)| *t == tab) {
            Ok(tab)
        } else {
            Err(format!("tab {} is not an agent tab", tab.0))
        }
    }
}

pub(crate) fn cdp(tab: TabId, method: &str, params: Value) -> Result<Value, String> {
    cdp_timeout(tab, method, params, OP_TIMEOUT)
}

fn cdp_timeout(
    tab: TabId,
    method: &str,
    params: Value,
    timeout: Duration,
) -> Result<Value, String> {
    // A fresh tab has no browser for a moment; wait for it (up to ~5 s).
    for _ in 0..50 {
        let (m, p) = (method.to_owned(), params.clone());
        match ask(
            |reply| Op::Cdp {
                tab,
                method: m,
                params: p,
                reply,
            },
            timeout,
        )
        .ok_or_else(|| format!("the browser did not answer {method}"))?
        {
            Err(e) if e.contains("not created yet") => {
                std::thread::sleep(Duration::from_millis(100))
            }
            other => return other,
        }
    }
    Err("the tab's page did not start".into())
}

fn approve(why: String) -> Result<bool, String> {
    Ok(ask(|reply| Op::McpApprove { why, reply }, DOORBELL_TIMEOUT).unwrap_or(false))
}

fn line_of(s: &Snapshot, r: &str) -> String {
    let tag = format!("[ref={r}]");
    s.text
        .lines()
        .find(|l| l.contains(&tag))
        .unwrap_or(r)
        .trim()
        .to_owned()
}

fn high_risk(line: &str) -> bool {
    let p = dsurf_agent::safety::Policy::new("", None);
    !matches!(
        p.check_click(line, None),
        dsurf_agent::safety::Verdict::Allow
    )
}

/// Executable path of the process that started the connecting bridge
/// (`dsurf-mcp`), i.e. the MCP client. Shown at the doorbell and used for
/// "always allow"; a self-reported client name alone proves nothing.
fn peer_parent_exe(stream: &Stream) -> Option<String> {
    use interprocess::local_socket::traits::StreamCommon;
    // `pid()` is `u32` on Windows and `i32` on Unix.
    #[allow(clippy::useless_conversion)]
    let pid = stream
        .peer_creds()
        .ok()
        .and_then(|c| c.pid())
        .and_then(|p| u32::try_from(p).ok());
    // macOS credentials (xucred) carry no pid: ask the socket directly.
    #[cfg(target_os = "macos")]
    let pid = pid.or_else(|| macos_peer_pid(stream));
    let parent = parent_pid(pid?)?;
    exe_of(parent)
}

#[cfg(target_os = "linux")]
fn parent_pid(pid: u32) -> Option<u32> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // pid (comm) state ppid ...: comm may contain spaces, so split after ')'.
    stat.rsplit_once(')')?
        .1
        .split_whitespace()
        .nth(1)?
        .parse()
        .ok()
}

#[cfg(target_os = "linux")]
fn exe_of(pid: u32) -> Option<String> {
    std::fs::read_link(format!("/proc/{pid}/exe"))
        .ok()
        .map(|p| p.to_string_lossy().into_owned())
}

#[cfg(target_os = "macos")]
fn ps_field(pid: u32, field: &str) -> Option<String> {
    let out = std::process::Command::new("ps")
        .args(["-o", field, "-p", &pid.to_string()])
        .output()
        .ok()?;
    let v = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (!v.is_empty()).then_some(v)
}

/// `getsockopt(SOL_LOCAL, LOCAL_PEERPID)`: the pid at the socket's other end.
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
fn macos_peer_pid(stream: &Stream) -> Option<u32> {
    use std::os::fd::{AsFd, AsRawFd};
    const SOL_LOCAL: i32 = 0;
    const LOCAL_PEERPID: i32 = 0x002;
    unsafe extern "C" {
        fn getsockopt(
            fd: i32,
            level: i32,
            name: i32,
            value: *mut std::ffi::c_void,
            len: *mut u32,
        ) -> i32;
    }
    let Stream::UdSocket(s) = stream;
    let fd = s.as_fd().as_raw_fd();
    let mut pid: i32 = 0;
    let mut len = std::mem::size_of::<i32>() as u32;
    // SAFETY: fd is a live socket borrowed from `stream`; pid/len point to
    // properly sized locals.
    let rc = unsafe {
        getsockopt(
            fd,
            SOL_LOCAL,
            LOCAL_PEERPID,
            (&raw mut pid).cast(),
            &raw mut len,
        )
    };
    (rc == 0 && pid > 0).then(|| pid as u32)
}

#[cfg(target_os = "macos")]
fn parent_pid(pid: u32) -> Option<u32> {
    ps_field(pid, "ppid=")?.parse().ok()
}

/// `comm` is the executable's full path on macOS.
#[cfg(target_os = "macos")]
fn exe_of(pid: u32) -> Option<String> {
    ps_field(pid, "comm=")
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn parent_pid(pid: u32) -> Option<u32> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    // SAFETY: plain Win32 calls; the snapshot handle is closed below and
    // the entry struct is sized as the API requires.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut found = None;
        if Process32FirstW(snap, &mut e) != 0 {
            loop {
                if e.th32ProcessID == pid {
                    found = Some(e.th32ParentProcessID);
                    break;
                }
                if Process32NextW(snap, &mut e) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
        found
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn exe_of(pid: u32) -> Option<String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    };
    // SAFETY: the buffer outlives the call and its length is passed in;
    // the process handle is closed.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len);
        CloseHandle(h);
        (ok != 0).then(|| String::from_utf16_lossy(&buf[..len as usize]))
    }
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn parent_pid(_pid: u32) -> Option<u32> {
    None
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn exe_of(_pid: u32) -> Option<String> {
    None
}
