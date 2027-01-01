//! Project spaces: a space linked to a code folder. The agent panel's
//! dcode-ai works there, and the servers running on this computer are
//! listed with the project they belong to.

use std::process::Command;

use super::*;

/// How dcode-ai in WSL names a Windows path, and the form two spellings of
/// one folder are compared in: `D:\a\b` and `/mnt/d/a/b` are the same.
pub(crate) fn unix_path(p: &str) -> String {
    let p = p.trim().replace('\\', "/");
    let p = p.trim_end_matches('/');
    for host in ["//wsl.localhost/", "//wsl$/"] {
        if p.to_lowercase().starts_with(host)
            && let Some((_, rest)) = p[host.len()..].split_once('/')
        {
            return format!("/{rest}");
        }
    }
    let b = p.as_bytes();
    if b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic() {
        return format!("/mnt/{}{}", (b[0] as char).to_ascii_lowercase(), &p[2..]);
    }
    p.to_owned()
}

/// The same folder for a dcode-ai that runs on Windows itself.
pub(crate) fn windows_path(p: &str) -> String {
    let u = p.trim().replace('\\', "/");
    if let Some(rest) = u.strip_prefix("/mnt/")
        && let Some(d) = rest.chars().next().filter(char::is_ascii_alphabetic)
        && matches!(rest.as_bytes().get(1), None | Some(b'/'))
    {
        let tail = rest[1..].replace('/', "\\");
        return format!(
            "{}:{}",
            d.to_ascii_uppercase(),
            if tail.is_empty() { "\\" } else { &tail }
        );
    }
    p.trim().to_owned()
}

fn same_folder(a: &str, b: &str) -> bool {
    let (a, b) = (unix_path(a), unix_path(b));
    // Windows drives do not care about case.
    if a.starts_with("/mnt/") && b.starts_with("/mnt/") {
        a.eq_ignore_ascii_case(&b)
    } else {
        a == b
    }
}

/// Last part of a path, for names.
fn folder_name(p: &str) -> String {
    let u = unix_path(p);
    u.rsplit('/')
        .next()
        .unwrap_or("")
        .chars()
        .take(40)
        .collect()
}

/// A full path to a folder dsurf can use. A folder inside WSL cannot be
/// looked at from Windows without starting WSL, so its shape is enough.
fn folder_ok(p: &str) -> bool {
    let p = p.trim();
    if p.is_empty() || p.len() > 500 || p.chars().any(char::is_control) {
        return false;
    }
    if cfg!(windows) {
        let w = windows_path(p);
        if w.starts_with('/') {
            return true;
        }
        let path = std::path::Path::new(&w);
        return path.is_absolute() && path.is_dir();
    }
    let path = std::path::Path::new(p);
    path.is_absolute() && path.is_dir()
}

/// A program listening on this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Server {
    pub port: u16,
    pub pid: u32,
    pub name: String,
    /// Its working folder, when known (WSL).
    pub folder: String,
    pub wsl: bool,
}

/// Programs that serve a site while it is worked on.
const RUNTIMES: [&str; 22] = [
    "node",
    "deno",
    "bun",
    "python",
    "python3",
    "py",
    "php",
    "ruby",
    "java",
    "javaw",
    "dotnet",
    "go",
    "cargo",
    "vite",
    "next-server",
    "esbuild",
    "uvicorn",
    "gunicorn",
    "flask",
    "hugo",
    "caddy",
    "nginx",
];

fn is_runtime(name: &str) -> bool {
    let n = name.to_lowercase();
    let n = n.strip_suffix(".exe").unwrap_or(&n);
    // "python3.12", "next-server (v15)"
    RUNTIMES.iter().any(|r| {
        n.strip_prefix(r)
            .is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_alphabetic()))
    })
}

/// `ss -Hltnp` plus each program's folder, as `port pid name folder` lines.
#[cfg(any(windows, target_os = "linux"))]
const SS: &str = r#"ss -Hltnp 2>/dev/null | while read -r _ _ _ addr _ who; do port=${addr##*:}; pid=${who#*pid=}; pid=${pid%%,*}; case "$pid" in ''|*[!0-9]*) continue;; esac; name=$(cat /proc/$pid/comm 2>/dev/null | tr ' ' '_'); echo "$port $pid $name $(readlink /proc/$pid/cwd 2>/dev/null)"; done"#;

/// The lines of [`SS`].
#[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]
fn parse_ss(out: &str, wsl: bool) -> Vec<Server> {
    let mut v: Vec<Server> = Vec::new();
    for l in out.lines() {
        let mut p = l.splitn(4, ' ');
        let (Some(port), Some(pid), Some(name)) = (
            p.next().and_then(|x| x.parse().ok()),
            p.next().and_then(|x| x.parse().ok()),
            p.next(),
        ) else {
            continue;
        };
        if !v.iter().any(|s| s.port == port) {
            v.push(Server {
                port,
                pid,
                name: name.to_owned(),
                folder: p.next().unwrap_or("").trim().to_owned(),
                wsl,
            });
        }
    }
    v
}

/// What listens on this computer and looks like a development server.
pub(super) fn servers() -> Vec<Server> {
    let mut all = local_servers();
    all.retain(|s| is_runtime(&s.name) && s.port >= 1024);
    all.sort_by_key(|s| (s.port, s.wsl));
    all.dedup_by_key(|s| s.port);
    all
}

#[cfg(windows)]
fn local_servers() -> Vec<Server> {
    let mut v = windows_listeners();
    // Servers in WSL: only when it is already running (asking starts it).
    if v.1 {
        let out = dsurf_mcp::client::no_window(&mut Command::new("wsl.exe"))
            .args(["-e", "sh", "-c", SS])
            .output();
        if let Ok(o) = out {
            v.0.extend(parse_ss(&String::from_utf8_lossy(&o.stdout), true));
        }
    }
    v.0
}

#[cfg(target_os = "linux")]
fn local_servers() -> Vec<Server> {
    Command::new("sh")
        .args(["-c", SS])
        .output()
        .map(|o| parse_ss(&String::from_utf8_lossy(&o.stdout), false))
        .unwrap_or_default()
}

#[cfg(not(any(windows, target_os = "linux")))]
fn local_servers() -> Vec<Server> {
    Vec::new()
}

/// Programs by id, and whether WSL runs.
#[cfg(windows)]
fn processes() -> (HashMap<u32, String>, bool) {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    let mut names = HashMap::new();
    let mut wsl = false;
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return (names, false);
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = u32::try_from(size_of::<PROCESSENTRY32W>()).unwrap_or(0);
        let mut more = Process32FirstW(snap, &mut e);
        while more != 0 {
            let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            let name = String::from_utf16_lossy(&e.szExeFile[..n]);
            wsl |=
                name.eq_ignore_ascii_case("vmmemWSL") || name.eq_ignore_ascii_case("wslrelay.exe");
            names.insert(e.th32ProcessID, name);
            more = Process32NextW(snap, &mut e);
        }
        CloseHandle(snap);
    }
    (names, wsl)
}

#[cfg(windows)]
fn windows_listeners() -> (Vec<Server>, bool) {
    let (names, wsl) = processes();
    let mut v: Vec<Server> = Vec::new();
    // `netstat` names the id of each listener, IPv4 and IPv6 alike.
    let out = dsurf_mcp::client::no_window(&mut Command::new("netstat.exe"))
        .args(["-ano", "-p", "TCP"])
        .output();
    let out6 = dsurf_mcp::client::no_window(&mut Command::new("netstat.exe"))
        .args(["-ano", "-p", "TCPv6"])
        .output();
    for o in [out, out6].into_iter().flatten() {
        for (port, pid) in parse_netstat(&String::from_utf8_lossy(&o.stdout)) {
            if let Some(name) = names.get(&pid)
                && !v.iter().any(|s| s.port == port)
            {
                v.push(Server {
                    port,
                    pid,
                    name: name.clone(),
                    folder: String::new(),
                    wsl: false,
                });
            }
        }
    }
    (v, wsl)
}

/// `(port, process)` of the listeners in `netstat -ano`. The state's name
/// depends on the language; a listener's far end is always port 0.
#[cfg_attr(not(windows), allow(dead_code))]
fn parse_netstat(out: &str) -> Vec<(u16, u32)> {
    out.lines()
        .filter_map(|l| {
            let c: Vec<&str> = l.split_whitespace().collect();
            if c.len() < 5 || c[0] != "TCP" || !c[2].ends_with(":0") {
                return None;
            }
            Some((
                c[1].rsplit(':').next()?.parse().ok()?,
                c.last()?.parse().ok()?,
            ))
        })
        .collect()
}

/// End the program of `s`, if it is still the one on that port.
fn stop(s: &Server) -> bool {
    if !servers()
        .iter()
        .any(|x| x.port == s.port && x.pid == s.pid && x.wsl == s.wsl)
    {
        return false;
    }
    let pid = s.pid.to_string();
    let mut c = if cfg!(windows) && s.wsl {
        let mut c = Command::new("wsl.exe");
        c.args(["-e", "kill", &pid]);
        c
    } else if cfg!(windows) {
        let mut c = Command::new("taskkill.exe");
        c.args(["/PID", &pid, "/T", "/F"]);
        c
    } else {
        let mut c = Command::new("kill");
        c.arg(&pid);
        c
    };
    dsurf_mcp::client::no_window(&mut c)
        .output()
        .is_ok_and(|o| o.status.success())
}

impl Browser {
    /// The code folder of the space `window` shows ("" = none).
    pub(super) fn project_of(&self, window: WindowId) -> String {
        self.windows
            .get(&window)
            .map(|m| m.workspace().project.clone())
            .unwrap_or_default()
    }

    /// Show the space linked to `folder`, making one if there is none.
    /// (dcode-ai opened it, or the user did.) Answers the space's name.
    pub(super) fn show_project(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        folder: &str,
    ) -> Option<String> {
        if !folder_ok(folder) || self.private_windows.contains(&window) {
            return None;
        }
        let m = self.windows.get(&window)?;
        let known = (m.workspaces.iter())
            .find(|w| !w.project.is_empty() && same_folder(&w.project, folder))
            .map(|w| w.id);
        if let Some(id) = known {
            self.windows.get_mut(&window)?.switch_workspace(id);
            self.apply(engine, window);
        } else {
            let name = folder_name(folder);
            self.run(
                engine,
                window,
                "new_workspace",
                &json!({"cmd": "new_workspace", "text": name, "icon": "ph:code"}),
            );
            let m = self.windows.get_mut(&window)?;
            let id = m.workspace().id;
            m.set_project(id, folder.trim());
        }
        self.dirty.insert(window);
        Some(self.windows.get(&window)?.workspace().name.clone())
    }

    /// Commands of project spaces; `None` = another command.
    pub(super) fn run_project(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        cmd: &str,
        v: &Value,
    ) -> Option<bool> {
        let text = v.get("text").and_then(Value::as_str).unwrap_or("").trim();
        Some(match cmd {
            "space_project" => {
                let id = v
                    .get("workspace")
                    .and_then(Value::as_u64)
                    .and_then(|n| u32::try_from(n).ok())
                    .or_else(|| self.windows.get(&window).map(|m| m.workspace().id))?;
                // A path copied from Explorer comes in quotes.
                let text = text.trim_matches('"').trim();
                if !text.is_empty() && !folder_ok(text) {
                    self.toast(engine, window, "No such folder. Enter its full path");
                    return Some(false);
                }
                let m = self.windows.get_mut(&window)?;
                m.set_project(id, text);
                self.dirty.insert(window);
                let msg = if text.is_empty() {
                    "The space is no longer linked to a folder".to_owned()
                } else {
                    format!(
                        "Linked to {}. dcode-ai works there from this space",
                        folder_name(text)
                    )
                };
                self.toast(engine, window, &msg);
                true
            }
            "servers_page" => {
                self.open_page_tab(engine, window, "servers.html");
                false
            }
            "servers_ready" | "servers_scan" => {
                if cmd == "servers_ready" {
                    self.push_state(engine, window);
                }
                std::thread::spawn(move || {
                    let found: Vec<Value> = servers()
                        .iter()
                        .map(|s| json!({"port": s.port, "pid": s.pid, "name": s.name, "folder": s.folder, "wsl": s.wsl}))
                        .collect();
                    super::on_command(
                        window,
                        json!({"cmd": "servers_found", "servers": found}).to_string(),
                    );
                });
                false
            }
            "servers_found" => {
                let mut list = v.get("servers").cloned().unwrap_or(json!([]));
                for s in list.as_array_mut().into_iter().flatten() {
                    let port = s["port"].as_u64().unwrap_or(0);
                    let folder = s["folder"].as_str().unwrap_or("").to_owned();
                    s["space"] = json!(self.space_of_server(engine, window, port, &folder));
                }
                self.servers_seen = list.clone();
                engine.dock_execute(
                    window,
                    &format!("window.dsurf && dsurf.servers && dsurf.servers({list})"),
                );
                false
            }
            "server_stop" => {
                // Only what the last list showed.
                let port = v.get("port").and_then(Value::as_u64);
                let Some(s) = self
                    .servers_seen
                    .as_array()
                    .and_then(|l| l.iter().find(|s| s["port"].as_u64() == port))
                else {
                    return Some(false);
                };
                let server = Server {
                    port: u16::try_from(s["port"].as_u64()?).ok()?,
                    pid: u32::try_from(s["pid"].as_u64()?).ok()?,
                    name: s["name"].as_str()?.to_owned(),
                    folder: String::new(),
                    wsl: s["wsl"] == true,
                };
                std::thread::spawn(move || {
                    let ok = stop(&server);
                    super::on_command(
                        window,
                        json!({"cmd": "server_stopped", "ok": ok, "port": server.port}).to_string(),
                    );
                });
                false
            }
            "server_stopped" => {
                let port = v.get("port").and_then(Value::as_u64).unwrap_or(0);
                let msg = if v.get("ok") == Some(&Value::Bool(true)) {
                    format!("Stopped the server on port {port}")
                } else {
                    format!("Could not stop the server on port {port}")
                };
                self.toast(engine, window, &msg);
                self.run(
                    engine,
                    window,
                    "servers_scan",
                    &json!({"cmd": "servers_scan"}),
                );
                false
            }
            _ => return None,
        })
    }

    /// The space a server belongs to: its folder is inside the space's, or
    /// the space has a tab on its port.
    fn space_of_server(
        &self,
        engine: &WebEngine,
        window: WindowId,
        port: u64,
        folder: &str,
    ) -> String {
        let Some(m) = self.windows.get(&window) else {
            return String::new();
        };
        let inside = |p: &str| {
            let (p, f) = (unix_path(p), unix_path(folder));
            !p.is_empty() && (f == p || f.starts_with(&format!("{p}/")))
        };
        let on_port = |t: &TabId| {
            engine.tab_state(*t).is_ok_and(|s| {
                let u = &s.current().url;
                dev::is_dev_url(u)
                    && url::Url::parse(u)
                        .ok()
                        .and_then(|u| u.port_or_known_default())
                        .map(u64::from)
                        == Some(port)
            })
        };
        m.workspaces
            .iter()
            .find(|w| !folder.is_empty() && inside(&w.project))
            .or_else(|| {
                m.workspaces
                    .iter()
                    .find(|w| w.pinned.iter().chain(&w.tabs).any(on_port))
            })
            .map(|w| w.name.clone())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_folder_however_it_is_written() {
        assert_eq!(unix_path(r"D:\work\App\"), "/mnt/d/work/App");
        assert_eq!(
            unix_path(r"\\wsl.localhost\Ubuntu\home\me\app"),
            "/home/me/app"
        );
        assert_eq!(windows_path("/mnt/d/work/App"), r"D:\work\App");
        assert_eq!(windows_path("/mnt/c"), r"C:\");
        assert_eq!(windows_path("/home/me"), "/home/me");
        assert_eq!(windows_path("/mnt/data/x"), "/mnt/data/x");
        assert!(same_folder(r"d:\Work\app", "/mnt/d/work/app/"));
        assert!(!same_folder("/home/me/App", "/home/me/app"));
        assert_eq!(folder_name(r"D:\work\App"), "App");
    }

    #[test]
    fn servers_are_read_from_the_systems_lists() {
        let out = "  Proto  Local Address  Foreign Address  State  PID\r\n\
            TCP    0.0.0.0:3000   0.0.0.0:0   LISTENING   412\r\n\
            TCP    127.0.0.1:3001 127.0.0.1:5000 ESTABLISHED 9\r\n\
            TCP    [::1]:5173     [::]:0      ABHOEREN    77\r\n";
        assert_eq!(parse_netstat(out), [(3000, 412), (5173, 77)]);
        let s = parse_ss(
            "3000 12 node /home/me/my app\n3000 12 node /x\nx y z\n8000 9 python3\n",
            true,
        );
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].folder, "/home/me/my app");
        for yes in ["node.exe", "python3.12", "next-server_(v15)", "Deno"] {
            assert!(is_runtime(yes), "{yes}");
        }
        for no in ["svchost.exe", "pythonista", "nodepad.exe", "postgres"] {
            assert!(!is_runtime(no), "{no}");
        }
    }
}
