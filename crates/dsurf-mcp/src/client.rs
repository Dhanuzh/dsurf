//! MCP **client**: lets dsurf's agent use tools from outside MCP servers
//! (stdio transport). Configured in `<profile>/mcp-servers.json`:
//!
//! ```json
//! { "servers": { "files": { "command": "npx", "args": ["-y", "@modelcontextprotocol/server-filesystem", "C:/notes"] } } }
//! ```
//!
//! The agent offers each server tool as `mcp__<server>__<tool>`; dsurf asks
//! the user before every call and treats results as untrusted.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct ServerSpec {
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    /// Extra environment variables for the server process.
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub servers: BTreeMap<String, ServerSpec>,
}

impl Config {
    pub fn load(path: &std::path::Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }
}

/// One running server.
#[derive(Debug)]
pub struct Server {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
    /// Tools as the server describes them (name, description, inputSchema).
    pub tools: Vec<Value>,
}

/// Start a console program from a GUI app without a console window popping up.
/// On Windows a GUI parent gives every console child its own new console
/// unless `CREATE_NO_WINDOW` is set; the child talks over pipes, so it needs none.
pub fn no_window(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

impl Server {
    /// Start, handshake and list tools.
    pub fn start(spec: &ServerSpec) -> Result<Self, String> {
        let mut child = no_window(&mut Command::new(&spec.command))
            .args(&spec.args)
            .envs(&spec.env)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("cannot start {}: {e}", spec.command))?;
        let stdin = child.stdin.take().ok_or("no stdin")?;
        let stdout = BufReader::new(child.stdout.take().ok_or("no stdout")?);
        let mut s = Self {
            child,
            stdin,
            stdout,
            next_id: 0,
            tools: Vec::new(),
        };
        s.request(
            "initialize",
            json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "dsurf", "version": env!("CARGO_PKG_VERSION")}}),
        )?;
        s.notify("notifications/initialized")?;
        let list = s.request("tools/list", json!({}))?;
        s.tools = list["tools"].as_array().cloned().unwrap_or_default();
        Ok(s)
    }

    fn notify(&mut self, method: &str) -> Result<(), String> {
        let line = json!({"jsonrpc": "2.0", "method": method}).to_string();
        writeln!(self.stdin, "{line}")
            .and_then(|()| self.stdin.flush())
            .map_err(|e| e.to_string())
    }

    fn request(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.next_id += 1;
        let id = self.next_id;
        let line =
            json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}).to_string();
        writeln!(self.stdin, "{line}")
            .and_then(|()| self.stdin.flush())
            .map_err(|e| e.to_string())?;
        // Skip notifications and unrelated messages until our reply.
        for _ in 0..1000 {
            let mut buf = String::new();
            if self.stdout.read_line(&mut buf).map_err(|e| e.to_string())? == 0 {
                return Err("server closed the connection".into());
            }
            let Ok(v) = serde_json::from_str::<Value>(&buf) else {
                continue;
            };
            if v["id"].as_u64() != Some(id) {
                continue;
            }
            if let Some(e) = v.get("error") {
                return Err(e["message"]
                    .as_str()
                    .map_or_else(|| e.to_string(), str::to_owned));
            }
            return Ok(v["result"].clone());
        }
        Err("no reply".into())
    }

    /// Call a tool; returns its text content and whether it reported an error.
    pub fn call(&mut self, tool: &str, args: Value) -> Result<(String, bool), String> {
        let r = self.request("tools/call", json!({"name": tool, "arguments": args}))?;
        let text = r["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| c["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n");
        Ok((text, r["isError"].as_bool().unwrap_or(false)))
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// All configured servers, started on first use.
#[derive(Debug, Default)]
pub struct Hub {
    config: Config,
    running: BTreeMap<String, Server>,
    failed: BTreeMap<String, String>,
}

/// Separator in agent tool names: `mcp__<server>__<tool>`.
pub const PREFIX: &str = "mcp__";

fn tool_name(server: &str, tool: &str) -> String {
    let clean = |s: &str| {
        s.chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect::<String>()
    };
    format!("{PREFIX}{}__{}", clean(server), clean(tool))
        .chars()
        .take(64)
        .collect()
}

impl Hub {
    pub fn new(config: Config) -> Self {
        Self {
            config,
            ..Self::default()
        }
    }

    fn ensure(&mut self) {
        for (name, spec) in &self.config.servers {
            if self.running.contains_key(name) || self.failed.contains_key(name) {
                continue;
            }
            match Server::start(spec) {
                Ok(s) => {
                    self.running.insert(name.clone(), s);
                }
                Err(e) => {
                    self.failed.insert(name.clone(), e);
                }
            }
        }
    }

    /// Tool definitions for the model (Messages API shape).
    pub fn tools(&mut self) -> Vec<Value> {
        self.ensure();
        let mut out = Vec::new();
        for (server, s) in &self.running {
            for t in &s.tools {
                let Some(tool) = t["name"].as_str() else {
                    continue;
                };
                let schema = t
                    .get("inputSchema")
                    .cloned()
                    .unwrap_or(json!({"type": "object"}));
                out.push(json!({
                    "name": tool_name(server, tool),
                    "description": format!("[outside tool from MCP server \"{server}\"; the user approves each call] {}",
                        t["description"].as_str().unwrap_or("")),
                    "input_schema": schema,
                }));
            }
        }
        out
    }

    /// Resolve an agent tool name to (server, tool).
    pub fn resolve(&mut self, name: &str) -> Option<(String, String)> {
        self.ensure();
        for (server, s) in &self.running {
            for t in &s.tools {
                if let Some(tool) = t["name"].as_str()
                    && tool_name(server, tool) == name
                {
                    return Some((server.clone(), tool.to_owned()));
                }
            }
        }
        None
    }

    pub fn call(
        &mut self,
        server: &str,
        tool: &str,
        args: Value,
    ) -> Result<(String, bool), String> {
        let s = self.running.get_mut(server).ok_or("server not running")?;
        let r = s.call(tool, args);
        if r.is_err() {
            // Restart next time.
            self.running.remove(server);
        }
        r
    }
}
