//! Model access for the dsurf agent.
//!
//! Claude through the Messages API over raw HTTP (there is no official Rust
//! SDK), and any OpenAI-compatible chat-completions endpoint: OpenAI,
//! OpenRouter, Google Gemini, Ollama, LM Studio or a custom server
//! ([`openai`]). The agent speaks the Messages API shapes; the OpenAI
//! adapter translates both ways. Bring-your-own-key: keys come from the
//! environment, the OS keychain or the settings file, and are only ever
//! sent to the provider's host.

pub mod openai;
pub use openai::{OpenAiCompat, PROVIDERS, Provider, provider};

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
    /// Prompt-cache reads and writes (Anthropic), part of the input.
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
    /// Answered in fast mode (billed at twice the price).
    pub fast: bool,
}

/// List prices in US dollars per million tokens: (input, output, cache
/// read). Cache writes cost 1.25x input. `None` for models dsurf does not
/// know (other providers, local models).
pub fn price_per_mtok(model: &str) -> Option<(f64, f64, f64)> {
    Some(match model {
        m if m.starts_with("claude-fable-5-2") || m.starts_with("claude-mythos-5-2") => {
            (8.0, 40.0, 0.20)
        }
        m if m.starts_with("claude-fable-5") || m.starts_with("claude-mythos-5") => {
            (10.0, 50.0, 1.0)
        }
        m if m.starts_with("claude-opus-5-5") => (4.0, 20.0, 0.20),
        m if m.starts_with("claude-opus-5") || m.starts_with("claude-opus-4") => (5.0, 25.0, 0.50),
        m if m.starts_with("claude-sonnet-5-5") => (2.0, 10.0, 0.10),
        m if m.starts_with("claude-sonnet-5") => (2.0, 10.0, 0.20),
        m if m.starts_with("claude-sonnet-4") => (3.0, 15.0, 0.30),
        m if m.starts_with("claude-haiku-5-5") => (0.10, 0.50, 0.01),
        m if m.starts_with("claude-haiku-4") => (1.0, 5.0, 0.10),
        _ => return None,
    })
}

impl Reply {
    /// What this reply cost at list prices (US dollars), if known.
    /// Fast mode bills twice the price.
    pub fn cost_usd(&self) -> Option<f64> {
        let fast = self.fast;
        let (i, o, r) = price_per_mtok(&self.model)?;
        let plain = self
            .input_tokens
            .saturating_sub(self.cache_read_tokens + self.cache_write_tokens);
        let usd = (plain as f64 * i
            + self.cache_write_tokens as f64 * i * 1.25
            + self.cache_read_tokens as f64 * r
            + self.output_tokens as f64 * o)
            / 1_000_000.0;
        Some(if fast { usd * 2.0 } else { usd })
    }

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
            // Anthropic reports cached input separately: all of it is input.
            input_tokens: v["usage"]["input_tokens"].as_u64().unwrap_or(0)
                + v["usage"]["cache_read_input_tokens"].as_u64().unwrap_or(0)
                + v["usage"]["cache_creation_input_tokens"]
                    .as_u64()
                    .unwrap_or(0),
            output_tokens: v["usage"]["output_tokens"].as_u64().unwrap_or(0),
            cache_read_tokens: v["usage"]["cache_read_input_tokens"].as_u64().unwrap_or(0),
            cache_write_tokens: v["usage"]["cache_creation_input_tokens"]
                .as_u64()
                .unwrap_or(0),
            fast: v["usage"]["speed"] == "fast",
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
    /// Model provider for the built-in agent: "anthropic" (default),
    /// "openai", "openrouter", "gemini", "ollama", "lmstudio" or "custom".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    /// Endpoint override (required for "custom"; local servers default to
    /// their usual port).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    /// Model per agent type ("research", "extract", ...), when it should
    /// differ from `model`.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub agent_models: std::collections::BTreeMap<String, String>,
    /// Fast mode for Claude Opus 5.5: up to 2.5x faster output at twice
    /// the price.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fast: Option<bool>,
    /// Stop an agent run once it has cost this much (US cents).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget_cents: Option<u32>,
    /// This run carries page content into a code folder: dcode-ai must ask
    /// before it runs anything. Set per run, never saved.
    #[serde(skip)]
    pub ask_first: bool,
}

impl Settings {
    /// The panel runs on dcode-ai.
    pub fn uses_dcode(&self) -> bool {
        self.backend.as_deref() == Some("dcode")
    }

    /// The agent can run: dcode-ai, a local server (no key), or a key.
    pub fn ready(&self) -> bool {
        self.uses_dcode() || !self.provider().needs_key || self.resolved_key().is_some()
    }

    /// The provider in use.
    pub fn provider(&self) -> &'static Provider {
        provider(self.provider.as_deref().unwrap_or("anthropic"))
    }

    /// The model in use (the provider's default when none is set).
    pub fn model_name(&self) -> String {
        self.model
            .clone()
            .filter(|m| !m.trim().is_empty())
            .unwrap_or_else(|| self.provider().default_model.to_owned())
    }

    /// The endpoint in use.
    pub fn endpoint(&self) -> String {
        self.base_url
            .clone()
            .filter(|u| !u.trim().is_empty())
            .unwrap_or_else(|| self.provider().base_url.to_owned())
            .trim_end_matches('/')
            .to_owned()
    }

    /// These settings with `model` for one run (e.g. an agent type's model).
    pub fn with_model(&self, model: &str) -> Self {
        let mut s = self.clone();
        if !model.trim().is_empty() {
            s.model = Some(model.trim().to_owned());
        }
        s
    }
}

/// The configured model, as a trait object: Claude or an OpenAI-compatible
/// endpoint.
pub fn connect(settings: &Settings) -> Result<Box<dyn Llm>, LlmError> {
    if settings.provider().id == "anthropic" {
        Ok(Box::new(Claude::new(settings)?))
    } else {
        Ok(Box::new(OpenAiCompat::new(settings)?))
    }
}

/// Model ids the provider offers (`GET /models`), for the settings picker.
pub fn list_models(settings: &Settings) -> Result<Vec<String>, LlmError> {
    let p = settings.provider();
    let key = settings.resolved_key();
    if p.needs_key && key.is_none() {
        return Err(LlmError::NoKey);
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .http_status_as_error(false)
        .user_agent("dsurf-agent")
        .build()
        .into();
    let url = if p.id == "anthropic" {
        "https://api.anthropic.com/v1/models?limit=100".to_owned()
    } else {
        format!("{}/models", settings.endpoint())
    };
    let mut req = agent.get(&url);
    if let Some(k) = &key {
        req = if p.id == "anthropic" {
            req.header("x-api-key", k)
                .header("anthropic-version", API_VERSION)
        } else {
            req.header("authorization", &format!("Bearer {k}"))
        };
    }
    let mut resp = req.call().map_err(|e| LlmError::Network(e.to_string()))?;
    let status = resp.status().as_u16();
    let v: Value = resp
        .body_mut()
        .read_json()
        .map_err(|e| LlmError::BadResponse(e.to_string()))?;
    if !(200..300).contains(&status) {
        let message = v["error"]["message"]
            .as_str()
            .or_else(|| v["error"].as_str())
            .unwrap_or("request failed")
            .to_owned();
        return Err(LlmError::Http { status, message });
    }
    let mut ids: Vec<String> = v["data"]
        .as_array()
        .or_else(|| v["models"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|m| m["id"].as_str().or_else(|| m["name"].as_str()))
        .map(|s| s.trim_start_matches("models/").to_owned())
        .collect();
    ids.sort();
    ids.dedup();
    Ok(ids)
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

    /// Environment, then the OS keychain, then the settings file. Each
    /// provider has its own key; the settings file holds the current one's.
    pub fn resolved_key(&self) -> Option<String> {
        let p = self.provider();
        p.env
            .iter()
            .find_map(|v| std::env::var(v).ok().filter(|k| !k.trim().is_empty()))
            .or_else(|| keychain::get(p.key_account))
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
        if keychain::set(self.provider().key_account, key) {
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
    pub fn get(account: &str) -> Option<String> {
        keyring::Entry::new(SERVICE, account)
            .ok()?
            .get_password()
            .ok()
            .filter(|k| !k.trim().is_empty())
    }

    /// True if the keychain took the change (Linux: needs a running
    /// Secret Service such as GNOME Keyring or KWallet).
    #[cfg(any(windows, target_os = "linux"))]
    pub fn set(account: &str, key: &str) -> bool {
        let Ok(entry) = keyring::Entry::new(SERVICE, account) else {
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
    pub fn get(_account: &str) -> Option<String> {
        None
    }

    #[cfg(not(any(windows, target_os = "linux")))]
    pub fn set(_account: &str, _key: &str) -> bool {
        false
    }
}

/// Claude over HTTPS.
pub struct Claude {
    key: String,
    model: String,
    fast: bool,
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
            model: settings.model_name(),
            fast: settings.fast == Some(true),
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
        let mut body = request_body(&self.model, system, tools, messages, effort);
        if self.fast && self.model.starts_with("claude-opus-5-5") {
            body["speed"] = json!("fast");
        }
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
    fn replies_know_their_cost() {
        let r = Reply::from_json(&json!({
            "content": [], "model": "claude-opus-5-5",
            "usage": {"input_tokens": 1000, "cache_read_input_tokens": 9000, "cache_creation_input_tokens": 0, "output_tokens": 500},
        }))
        .unwrap();
        assert_eq!(r.input_tokens, 10_000);
        // 1000 x $4 + 9000 x $0.20 + 500 x $20 per million.
        let c = r.cost_usd().unwrap();
        assert!((c - 0.0158).abs() < 1e-9, "{c}");
        assert!(price_per_mtok("llama3").is_none());
        let fast = Reply { fast: true, ..r };
        assert!((fast.cost_usd().unwrap() - 0.0316).abs() < 1e-9);
    }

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
