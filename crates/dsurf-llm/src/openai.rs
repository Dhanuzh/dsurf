//! OpenAI-compatible chat completions (OpenAI, OpenRouter, Gemini's
//! OpenAI endpoint, Ollama, LM Studio, custom servers).
//!
//! The agent keeps the Messages API shapes; this module translates the
//! request (system, tools, text, images, tool calls and results) into
//! `/chat/completions` and the reply back into content blocks, so the rest
//! of dsurf does not know which provider answered.

use std::time::Duration;

use serde_json::{Value, json};

use crate::{DEFAULT_MODEL, Effort, Llm, LlmError, Reply, Settings};

/// A model provider.
#[derive(Debug)]
pub struct Provider {
    pub id: &'static str,
    pub name: &'static str,
    /// OpenAI-compatible base URL (ends before `/chat/completions`).
    pub base_url: &'static str,
    pub default_model: &'static str,
    pub needs_key: bool,
    /// Environment variables checked for the key, in order.
    pub env: &'static [&'static str],
    /// Keychain account of its key.
    pub key_account: &'static str,
    /// Runs on this computer (page content never leaves it).
    pub local: bool,
}

pub const PROVIDERS: &[Provider] = &[
    Provider {
        id: "anthropic",
        name: "Anthropic (Claude)",
        base_url: "https://api.anthropic.com/v1",
        default_model: DEFAULT_MODEL,
        needs_key: true,
        env: &["ANTHROPIC_API_KEY"],
        key_account: "anthropic-api-key",
        local: false,
    },
    Provider {
        id: "openai",
        name: "OpenAI",
        base_url: "https://api.openai.com/v1",
        default_model: "gpt-5",
        needs_key: true,
        env: &["OPENAI_API_KEY"],
        key_account: "openai-api-key",
        local: false,
    },
    Provider {
        id: "openrouter",
        name: "OpenRouter",
        base_url: "https://openrouter.ai/api/v1",
        default_model: "anthropic/claude-sonnet-5.5",
        needs_key: true,
        env: &["OPENROUTER_API_KEY"],
        key_account: "openrouter-api-key",
        local: false,
    },
    Provider {
        id: "gemini",
        name: "Google Gemini",
        base_url: "https://generativelanguage.googleapis.com/v1beta/openai",
        default_model: "gemini-2.5-pro",
        needs_key: true,
        env: &["GEMINI_API_KEY", "GOOGLE_API_KEY"],
        key_account: "gemini-api-key",
        local: false,
    },
    Provider {
        id: "ollama",
        name: "Ollama (local)",
        base_url: "http://localhost:11434/v1",
        default_model: "llama3.1",
        needs_key: false,
        env: &[],
        key_account: "ollama-api-key",
        local: true,
    },
    Provider {
        id: "lmstudio",
        name: "LM Studio (local)",
        base_url: "http://localhost:1234/v1",
        default_model: "local-model",
        needs_key: false,
        env: &[],
        key_account: "lmstudio-api-key",
        local: true,
    },
    Provider {
        id: "custom",
        name: "Other OpenAI-compatible server",
        base_url: "http://localhost:8000/v1",
        default_model: "default",
        needs_key: false,
        env: &[],
        key_account: "custom-api-key",
        local: false,
    },
];

/// The provider with `id` (Anthropic for unknown ids).
pub fn provider(id: &str) -> &'static Provider {
    PROVIDERS
        .iter()
        .find(|p| p.id == id)
        .unwrap_or(&PROVIDERS[0])
}

/// An OpenAI-compatible endpoint.
pub struct OpenAiCompat {
    key: Option<String>,
    model: String,
    url: String,
    agent: ureq::Agent,
    provider: &'static str,
}

impl std::fmt::Debug for OpenAiCompat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenAiCompat")
            .field("provider", &self.provider)
            .field("model", &self.model)
            .finish_non_exhaustive()
    }
}

impl OpenAiCompat {
    pub fn new(settings: &Settings) -> Result<Self, LlmError> {
        let p = settings.provider();
        let key = settings.resolved_key();
        if p.needs_key && key.is_none() {
            return Err(LlmError::NoKey);
        }
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(600)))
            .http_status_as_error(false)
            .user_agent("dsurf-agent")
            .build()
            .into();
        Ok(Self {
            key,
            model: settings.model_name(),
            url: format!("{}/chat/completions", settings.endpoint()),
            agent,
            provider: p.id,
        })
    }
}

/// Messages API tools → OpenAI function tools (server tools are dropped).
pub fn tools_to_openai(tools: &[Value]) -> Vec<Value> {
    tools
        .iter()
        .filter(|t| t.get("input_schema").is_some())
        .map(|t| {
            json!({
                "type": "function",
                "function": {
                    "name": t["name"],
                    "description": t["description"].as_str().unwrap_or(""),
                    "parameters": t["input_schema"],
                }
            })
        })
        .collect()
}

fn text_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(a) => a
            .iter()
            .filter_map(|b| b["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        other => other.to_string(),
    }
}

/// Messages API conversation → OpenAI chat messages.
pub fn messages_to_openai(system: &str, messages: &[Value]) -> Vec<Value> {
    let mut out = Vec::new();
    if !system.is_empty() {
        out.push(json!({"role": "system", "content": system}));
    }
    for m in messages {
        let role = m["role"].as_str().unwrap_or("user");
        let content = &m["content"];
        let Some(blocks) = content.as_array() else {
            out.push(json!({"role": role, "content": text_of(content)}));
            continue;
        };
        if role == "assistant" {
            let text: Vec<&str> = blocks
                .iter()
                .filter(|b| b["type"] == "text")
                .filter_map(|b| b["text"].as_str())
                .collect();
            let calls: Vec<Value> = blocks
                .iter()
                .filter(|b| b["type"] == "tool_use")
                .map(|b| {
                    json!({
                        "id": b["id"],
                        "type": "function",
                        "function": {"name": b["name"], "arguments": b["input"].to_string()},
                    })
                })
                .collect();
            let mut msg = json!({"role": "assistant", "content": text.join("\n")});
            if !calls.is_empty() {
                msg["tool_calls"] = Value::Array(calls);
            }
            out.push(msg);
            continue;
        }
        // User turn: tool results become `tool` messages (first, right after
        // the assistant's calls); text and images stay one user message.
        let mut parts: Vec<Value> = Vec::new();
        for b in blocks {
            match b["type"].as_str() {
                Some("tool_result") => {
                    let mut text = text_of(&b["content"]);
                    if b["is_error"] == true {
                        text = format!("Error: {text}");
                    }
                    out.push(
                        json!({"role": "tool", "tool_call_id": b["tool_use_id"], "content": text}),
                    );
                    // Screenshots in a tool result go along as an image.
                    for img in b["content"].as_array().into_iter().flatten() {
                        if img["type"] == "image" {
                            parts.push(image_part(img));
                        }
                    }
                }
                Some("text") => parts.push(json!({"type": "text", "text": b["text"]})),
                Some("image") => parts.push(image_part(b)),
                _ => {}
            }
        }
        if !parts.is_empty() {
            let only_text = parts.iter().all(|p| p["type"] == "text");
            if only_text {
                let t: Vec<&str> = parts.iter().filter_map(|p| p["text"].as_str()).collect();
                out.push(json!({"role": "user", "content": t.join("\n")}));
            } else {
                out.push(json!({"role": "user", "content": parts}));
            }
        }
    }
    out
}

fn image_part(b: &Value) -> Value {
    let src = &b["source"];
    let url = if src["type"] == "base64" {
        format!(
            "data:{};base64,{}",
            src["media_type"].as_str().unwrap_or("image/png"),
            src["data"].as_str().unwrap_or("")
        )
    } else {
        src["url"].as_str().unwrap_or("").to_owned()
    };
    json!({"type": "image_url", "image_url": {"url": url}})
}

/// Request body (separate for tests).
pub fn request_body(model: &str, system: &str, tools: &[Value], messages: &[Value]) -> Value {
    let mut body = json!({
        "model": model,
        "messages": messages_to_openai(system, messages),
    });
    let t = tools_to_openai(tools);
    if !t.is_empty() {
        body["tools"] = Value::Array(t);
        body["tool_choice"] = json!("auto");
    }
    body
}

/// OpenAI reply → Messages API reply.
pub fn reply_from_openai(v: &Value) -> Result<Reply, LlmError> {
    let choice = &v["choices"][0];
    let msg = &choice["message"];
    if msg.is_null() {
        return Err(LlmError::BadResponse("no choices".into()));
    }
    let mut content = Vec::new();
    if let Some(t) = msg["content"].as_str().filter(|t| !t.trim().is_empty()) {
        content.push(json!({"type": "text", "text": t}));
    }
    for (i, c) in msg["tool_calls"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        let args = &c["function"]["arguments"];
        let input = match args {
            Value::String(s) if s.trim().is_empty() => json!({}),
            Value::String(s) => serde_json::from_str(s).unwrap_or_else(|_| json!({"_raw": s})),
            Value::Object(_) => args.clone(),
            _ => json!({}),
        };
        let id = c["id"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map_or_else(|| format!("call_{i}"), str::to_owned);
        content.push(
            json!({"type": "tool_use", "id": id, "name": c["function"]["name"], "input": input}),
        );
    }
    let has_calls = content.iter().any(|b| b["type"] == "tool_use");
    let stop = match choice["finish_reason"].as_str().unwrap_or("") {
        _ if has_calls => "tool_use",
        "length" => "max_tokens",
        "content_filter" => "refusal",
        _ => "end_turn",
    };
    Ok(Reply {
        content,
        stop_reason: stop.to_owned(),
        model: v["model"].as_str().unwrap_or_default().to_owned(),
        input_tokens: v["usage"]["prompt_tokens"].as_u64().unwrap_or(0),
        output_tokens: v["usage"]["completion_tokens"].as_u64().unwrap_or(0),
        cache_read_tokens: 0,
        cache_write_tokens: 0,
        fast: false,
    })
}

impl Llm for OpenAiCompat {
    fn complete(
        &mut self,
        system: &str,
        tools: &[Value],
        messages: &[Value],
        _effort: Effort,
    ) -> Result<Reply, LlmError> {
        let body = request_body(&self.model, system, tools, messages);
        let mut req = self
            .agent
            .post(&self.url)
            .header("content-type", "application/json");
        if let Some(k) = &self.key {
            req = req.header("authorization", &format!("Bearer {k}"));
        }
        if self.provider == "openrouter" {
            req = req.header("x-title", "dsurf");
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
                .or_else(|| v["error"].as_str())
                .or_else(|| v[0]["error"]["message"].as_str())
                .unwrap_or("request failed")
                .to_owned();
            return Err(LlmError::Http { status, message });
        }
        reply_from_openai(&v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translates_a_tool_round_trip() {
        let tools = [
            json!({"name": "click", "description": "Click", "strict": true,
            "input_schema": {"type": "object", "properties": {"ref": {"type": "string"}}}}),
            json!({"type": "web_search_20250305", "name": "web_search"}),
        ];
        let msgs = [
            json!({"role": "user", "content": "Open the docs"}),
            json!({"role": "assistant", "content": [
                {"type": "thinking", "thinking": "", "signature": "s"},
                {"type": "text", "text": "Clicking."},
                {"type": "tool_use", "id": "t1", "name": "click", "input": {"ref": "e3"}}]}),
            json!({"role": "user", "content": [
                {"type": "tool_result", "tool_use_id": "t1", "content": [{"type": "text", "text": "ok"}]},
                {"type": "text", "text": "Page now: ..."}]}),
        ];
        let b = request_body("gpt-5", "sys", &tools, &msgs);
        let m = b["messages"].as_array().expect("messages");
        assert_eq!(m[0], json!({"role": "system", "content": "sys"}));
        assert_eq!(m[1], json!({"role": "user", "content": "Open the docs"}));
        assert_eq!(m[2]["content"], "Clicking.");
        assert_eq!(
            m[2]["tool_calls"][0]["function"]["arguments"],
            r#"{"ref":"e3"}"#
        );
        assert_eq!(
            m[3],
            json!({"role": "tool", "tool_call_id": "t1", "content": "ok"})
        );
        assert_eq!(m[4], json!({"role": "user", "content": "Page now: ..."}));
        assert_eq!(
            b["tools"].as_array().map(Vec::len),
            Some(1),
            "server tools dropped"
        );
        assert_eq!(b["tools"][0]["function"]["name"], "click");

        let r = reply_from_openai(
            &json!({"model": "gpt-5", "choices": [{"finish_reason": "tool_calls",
            "message": {"content": null, "tool_calls": [{"id": "c9", "type": "function",
                "function": {"name": "finish", "arguments": "{\"answer\":\"done\"}"}}]}}],
            "usage": {"prompt_tokens": 12, "completion_tokens": 3}}),
        )
        .expect("reply");
        assert_eq!(r.stop_reason, "tool_use");
        assert_eq!(
            r.tool_calls(),
            vec![("c9".into(), "finish".into(), json!({"answer": "done"}))]
        );
        assert_eq!((r.input_tokens, r.output_tokens), (12, 3));

        let t = reply_from_openai(
            &json!({"choices": [{"finish_reason": "stop", "message": {"content": "Hi"}}]}),
        )
        .expect("text");
        assert_eq!(
            (t.text().as_str(), t.stop_reason.as_str()),
            ("Hi", "end_turn")
        );
        assert!(reply_from_openai(&json!({"error": "x"})).is_err());
    }

    #[test]
    fn providers_and_readiness() {
        let s = Settings {
            provider: Some("ollama".into()),
            ..Default::default()
        };
        assert!(s.ready(), "local servers need no key");
        assert_eq!(s.endpoint(), "http://localhost:11434/v1");
        assert_eq!(s.model_name(), "llama3.1");
        let c = Settings {
            provider: Some("custom".into()),
            base_url: Some("http://box:9000/v1/".into()),
            ..Default::default()
        };
        assert_eq!(c.endpoint(), "http://box:9000/v1");
        assert_eq!(provider("nope").id, "anthropic");
        assert_eq!(Settings::default().model_name(), DEFAULT_MODEL);
    }
}
