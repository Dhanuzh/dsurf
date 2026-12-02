//! Model access for the dsurf agent (PLAN.md §5.4).
//!
//! Claude through the Messages API over raw HTTP: there is no official
//! Rust SDK. Bring-your-own-key: the key comes from `ANTHROPIC_API_KEY` or
//! the agent settings file; it is only ever sent to the API host.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Default model.
pub const DEFAULT_MODEL: &str = "claude-opus-5-5";
const API_URL: &str = "https://api.anthropic.com/v1/messages";
const API_VERSION: &str = "2026-10-21";
/// Server-side refusal fallback (routes a declined request to another
/// model inside the same call).
const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LlmError {
    #[error("no API key: set ANTHROPIC_API_KEY or add a key in dsurf's agent settings")]
    NoKey,
    #[error("HTTP {status}: {message}")]
    Http { status: u16, message: String },
    #[error("network: {0}")]
    Network(String),
    #[error("bad response: {0}")]
    BadResponse(String),
}

/// One model reply.
#[derive(Debug, Clone, PartialEq)]
pub struct Reply {
    /// Content blocks exactly as returned. Append them unchanged to the
    /// conversation (thinking blocks must be passed back as-is).
    pub content: Vec<Value>,
    /// `end_turn`, `tool_use`, `max_tokens`, `refusal`, ...
    pub stop_reason: String,
    pub model: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
}

impl Reply {
    /// Concatenated text blocks.
    pub fn text(&self) -> String {
        self.content
            .iter()
            .filter(|b| b["type"] == "text")
            .filter_map(|b| b["text"].as_str())
            .collect::<Vec<_>>()
            .join("")
    }

    /// `(id, name, input)` of each tool call.
    pub fn tool_calls(&self) -> Vec<(String, String, Value)> {
        self.content
            .iter()
            .filter(|b| b["type"] == "tool_use")
            .map(|b| {
                (
                    b["id"].as_str().unwrap_or_default().to_owned(),
                    b["name"].as_str().unwrap_or_default().to_owned(),
                    b["input"].clone(),
                )
            })
            .collect()
    }

    pub fn from_json(v: &Value) -> Result<Self, LlmError> {
        let content = v["content"]
            .as_array()
            .cloned()
            .ok_or_else(|| LlmError::BadResponse("no content".into()))?;
        Ok(Self {
            content,
            stop_reason: v["stop_reason"].as_str().unwrap_or_default().to_owned(),
            model: v["model"].as_str().unwrap_or_default().to_owned(),
            input_tokens: v["usage"]["input_tokens"].as_u64().unwrap_or(0),
            output_tokens: v["usage"]["output_tokens"].as_u64().unwrap_or(0),
        })
    }
}

/// A chat model with tool use.
pub trait Llm: Send {
    /// `messages` and `tools` use the Messages API shapes.
    fn complete(
        &mut self,
        system: &str,
        tools: &[Value],
        messages: &[Value],
        effort: Effort,
    ) -> Result<Reply, LlmError>;
}

/// Reasoning effort (`output_config.effort`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effort {
    Low,
    Medium,
    High,
}

/// Agent model settings (stored in the profile's `agent.json`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Which agent runs the panel: `None`/"claude" (built-in, API key) or
    /// "dcode" (the dcode-ai coding agent over ACP: the user's Claude plan,
    /// Copilot or a local model; no key in dsurf).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backend: Option<String>,
    /// Command that starts dcode-ai's ACP server (default: `dcode-ai acp`,
    /// through WSL on Windows when dcode-ai is not on the Windows PATH).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dcode_command: Option<Vec<String>>,
    /// Working folder for dcode-ai sessions (default: its home folder).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dcode_cwd: Option<String>,
}

impl Settings {
    /// The panel runs on dcode-ai.
    pub fn uses_dcode(&self) -> bool {
        self.backend.as_deref() == Some("dcode")
    }

    /// The agent can run (a key, or dcode-ai which needs none).
    pub fn ready(&self) -> bool {
        self.uses_dcode() || self.resolved_key().is_some()
    }
}

impl Settings {
    pub fn load(path: &std::path::Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    /// Write with owner-only permissions on Unix.
    pub fn save(&self, path: &std::path::Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("tmp");
        std::fs::write(
            &tmp,
            serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?,
        )?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
        }
        std::fs::rename(&tmp, path)
    }

    /// Environment, then the OS keychain, then the settings file.
    pub fn resolved_key(&self) -> Option<String> {
        std::env::var("ANTHROPIC_API_KEY")
            .ok()
            .filter(|k| !k.trim().is_empty())
            .or_else(keychain::get)
            .or_else(|| self.api_key.clone().filter(|k| !k.trim().is_empty()))
    }

    /// Store `key` (empty = forget it): in the OS keychain when available,
    /// otherwise in this settings file. Returns where it went.
    pub fn store_key(
        &mut self,
        key: &str,
        path: &std::path::Path,
    ) -> std::io::Result<&'static str> {
        let key = key.trim();
        if keychain::set(key) {
            self.api_key = None;
            self.save(path)?;
            return Ok("system keychain");
        }
        self.api_key = Some(key.to_owned()).filter(|k| !k.is_empty());
        self.save(path)?;
        Ok("profile settings file")
    }
}

mod keychain {
    #[cfg(any(windows, target_os = "linux"))]
    const SERVICE: &str = "dsurf agent";
    #[cfg(any(windows, target_os = "linux"))]
    const ACCOUNT: &str = "anthropic-api-key";

    #[cfg(any(windows, target_os = "linux"))]
    pub fn get() -> Option<String> {
        keyring::Entry::new(SERVICE, ACCOUNT)
            .ok()?
            .get_password()
            .ok()
            .filter(|k| !k.trim().is_empty())
    }

    /// True if the keychain took the change (Linux: needs a running
    /// Secret Service such as GNOME Keyring or KWallet).
    #[cfg(any(windows, target_os = "linux"))]
    pub fn set(key: &str) -> bool {
        let Ok(entry) = keyring::Entry::new(SERVICE, ACCOUNT) else {
            return false;
        };
        if key.is_empty() {
            matches!(
                entry.delete_credential(),
                Ok(()) | Err(keyring::Error::NoEntry)
            )
        } else {
            entry.set_password(key).is_ok()
        }
    }

    #[cfg(not(any(windows, target_os = "linux")))]
    pub fn get() -> Option<String> {
        None
    }

    #[cfg(not(any(windows, target_os = "linux")))]
    pub fn set(_key: &str) -> bool {
        false
    }
}

/// Claude over HTTPS.
pub struct Claude {
    key: String,
    model: String,
    agent: ureq::Agent,
    url: String,
}

impl std::fmt::Debug for Claude {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Claude")
            .field("model", &self.model)
            .finish_non_exhaustive()
    }
}

impl Claude {
    pub fn new(settings: &Settings) -> Result<Self, LlmError> {
        let key = settings.resolved_key().ok_or(LlmError::NoKey)?;
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(600)))
            .http_status_as_error(false)
            .user_agent("dsurf-agent")
            .build()
            .into();
        Ok(Self {
            key,
            model: settings
                .model
                .clone()
                .unwrap_or_else(|| DEFAULT_MODEL.to_owned()),
            agent,
            url: API_URL.to_owned(),
        })
    }

    pub fn model(&self) -> &str {
        &self.model
    }
}

/// Request body (separate for tests).
pub fn request_body(
    model: &str,
    system: &str,
    tools: &[Value],
    messages: &[Value],
    effort: Effort,
) -> Value {
    let mut body = json!({
        "model": model,
        "max_tokens": 16000,
        "system": system,
        "messages": messages,
        "output_config": { "effort": effort },
        // Cache the stable prefix (system + tools + earlier turns).
        "cache_control": { "type": "ephemeral" },
    });
    if !tools.is_empty() {
        body["tools"] = Value::Array(tools.to_vec());
    }
    if model.starts_with("claude-opus-5")
        || model.starts_with("claude-fable-5")
        || model == "claude-sonnet-5-5"
    {
        body["fallbacks"] = json!("default");
    }
    body
}

impl Llm for Claude {
    fn complete(
        &mut self,
        system: &str,
        tools: &[Value],
        messages: &[Value],
        effort: Effort,
    ) -> Result<Reply, LlmError> {
        let body = request_body(&self.model, system, tools, messages, effort);
        let mut req = self
            .agent
            .post(&self.url)
            .header("x-api-key", &self.key)
            .header("anthropic-version", API_VERSION)
            .header("content-type", "application/json");
        if body.get("fallbacks").is_some() {
            req = req.header("anthropic-beta", FALLBACK_BETA);
        }
        let mut resp = req
            .send_json(&body)
            .map_err(|e| LlmError::Network(e.to_string()))?;
        let status = resp.status().as_u16();
        let v: Value = resp
            .body_mut()
            .read_json()
            .map_err(|e| LlmError::BadResponse(e.to_string()))?;
        if !(200..300).contains(&status) {
            let message = v["error"]["message"]
                .as_str()
                .unwrap_or("request failed")
                .to_owned();
            return Err(LlmError::Http { status, message });
        }
        Reply::from_json(&v)
    }
}

/// Scripted model for tests: returns the queued replies in order.
#[derive(Debug, Default)]
pub struct Scripted {
    pub replies: std::collections::VecDeque<Value>,
    /// Every request seen: (system, messages).
    pub seen: Vec<(String, Vec<Value>)>,
}

impl Llm for Scripted {
    fn complete(
        &mut self,
        system: &str,
        _tools: &[Value],
        messages: &[Value],
        _effort: Effort,
    ) -> Result<Reply, LlmError> {
        self.seen.push((system.to_owned(), messages.to_vec()));
        let v = self
            .replies
            .pop_front()
            .ok_or_else(|| LlmError::BadResponse("script exhausted".into()))?;
        Reply::from_json(&v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_shape() {
        let b = request_body(
            "claude-opus-5-5",
            "sys",
            &[json!({"name": "t"})],
            &[json!({"role": "user", "content": "hi"})],
            Effort::High,
        );
        assert_eq!(b["model"], "claude-opus-5-5");
        assert_eq!(b["output_config"]["effort"], "high");
        assert_eq!(b["fallbacks"], "default");
        assert!(
            b.get("thinking").is_none(),
            "Opus 5.5: thinking always on; omit the param"
        );
        assert!(b.get("temperature").is_none());
        let h = request_body("claude-haiku-5-5", "s", &[], &[], Effort::Low);
        assert!(h.get("fallbacks").is_none() && h.get("tools").is_none());
    }

    #[test]
    fn reply_parsing() {
        let r = Reply::from_json(&json!({
            "model": "claude-opus-5-5",
            "stop_reason": "tool_use",
            "content": [
                {"type": "thinking", "thinking": "", "signature": "x"},
                {"type": "text", "text": "Clicking."},
                {"type": "tool_use", "id": "toolu_1", "name": "click", "input": {"ref": "e3"}}
            ],
            "usage": {"input_tokens": 10, "output_tokens": 5}
        }))
        .unwrap();
        assert_eq!(r.text(), "Clicking.");
        assert_eq!(
            r.tool_calls(),
            vec![("toolu_1".into(), "click".into(), json!({"ref": "e3"}))]
        );
        assert_eq!(r.content.len(), 3, "thinking kept for replay");
    }

    #[test]
    fn settings_round_trip() {
        let dir = std::env::temp_dir().join(format!("dsurf-llm-{}", std::process::id()));
        let p = dir.join("agent.json");
        let s = Settings {
            api_key: Some("k".into()),
            backend: Some("dcode".into()),
            ..Settings::default()
        };
        s.save(&p).unwrap();
        assert_eq!(Settings::load(&p), s);
        assert!(s.uses_dcode() && s.ready());
        assert_eq!(Settings::load(&dir.join("none.json")), Settings::default());
        let _ = std::fs::remove_dir_all(dir);
    }
}
