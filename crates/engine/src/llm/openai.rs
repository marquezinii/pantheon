//! OpenAI-compatible `/chat/completions` client (OpenAI, DeepSeek, xAI,
//! Gemini, OpenRouter, OpenCode Zen, Nous, Groq, Ollama and others).

use anyhow::{Result, bail};
use async_trait::async_trait;
use serde_json::{Map, Value, json};

use super::{ChatModel, Msg, Reply, ToolCall, ToolSpec, http_client, send_with_retry};
use crate::util::truncate_end;

pub struct OpenAiClient {
    http: reqwest::Client,
    base_url: String,
    api_key: Option<String>,
    model: String,
}

impl OpenAiClient {
    pub fn new(base_url: &str, api_key: Option<String>, model: &str) -> Self {
        OpenAiClient {
            http: http_client(),
            base_url: base_url.trim_end_matches('/').to_string(),
            api_key,
            model: model.to_string(),
        }
    }

    fn build_messages(system: &str, messages: &[Msg]) -> Vec<Value> {
        let mut out = vec![json!({"role": "system", "content": system})];
        for message in messages {
            out.push(match message {
                Msg::User(text) => json!({"role": "user", "content": text}),
                Msg::Assistant(raw) => raw.clone(),
                Msg::ToolResult { call_id, content, .. } => {
                    json!({"role": "tool", "tool_call_id": call_id, "content": content})
                }
            });
        }
        out
    }
}

/// The parts of an assistant message worth replaying on the next turn.
fn replayable(message: &Value) -> Value {
    let mut kept = Map::new();
    kept.insert("role".into(), json!("assistant"));
    let has_tool_calls = message["tool_calls"].as_array().is_some_and(|calls| !calls.is_empty());
    let content = match &message["content"] {
        Value::Null if has_tool_calls => Value::Null,
        Value::Null => json!(""),
        other => other.clone(),
    };
    kept.insert("content".into(), content);
    for key in ["tool_calls", "reasoning_content", "reasoning_details"] {
        if let Some(value) = message.get(key)
            && !value.is_null()
        {
            kept.insert(key.into(), value.clone());
        }
    }
    Value::Object(kept)
}

fn content_text(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts.iter().filter_map(|part| part["text"].as_str()).collect::<Vec<_>>().join(""),
        _ => String::new(),
    }
}

pub(crate) fn parse_reply(response: &Value) -> Result<Reply> {
    let Some(message) = response["choices"].get(0).map(|choice| &choice["message"]) else {
        bail!("resposta sem `choices`: {}", truncate_end(&response.to_string(), 600));
    };
    let mut tool_calls = Vec::new();
    if let Some(calls) = message["tool_calls"].as_array() {
        for (index, call) in calls.iter().enumerate() {
            let name = call["function"]["name"].as_str().unwrap_or_default().to_string();
            let raw_arguments = &call["function"]["arguments"];
            let arguments = match raw_arguments {
                Value::String(text) if text.trim().is_empty() => json!({}),
                Value::String(text) => serde_json::from_str(text).unwrap_or_else(|_| json!({"_raw": text})),
                Value::Null => json!({}),
                other => other.clone(),
            };
            let id = call["id"].as_str().map(str::to_string).unwrap_or_else(|| format!("call_{index}"));
            tool_calls.push(ToolCall { id, name, arguments });
        }
    }
    // Some providers omit ids; make sure the replayed message carries the ones we use.
    let mut raw = replayable(message);
    if let Some(calls) = raw.get_mut("tool_calls").and_then(Value::as_array_mut) {
        for (call, parsed) in calls.iter_mut().zip(&tool_calls) {
            if call.get("id").and_then(Value::as_str).is_none() {
                call["id"] = json!(parsed.id);
            }
            if call.get("type").is_none() {
                call["type"] = json!("function");
            }
        }
    }
    Ok(Reply { text: content_text(&message["content"]), tool_calls, raw })
}

#[async_trait]
impl ChatModel for OpenAiClient {
    async fn chat(&self, system: &str, messages: &[Msg], tools: &[ToolSpec]) -> Result<Reply> {
        let mut body = json!({
            "model": self.model,
            "messages": Self::build_messages(system, messages),
        });
        if !tools.is_empty() {
            body["tools"] = Value::Array(
                tools
                    .iter()
                    .map(|tool| {
                        json!({
                            "type": "function",
                            "function": {
                                "name": tool.name,
                                "description": tool.description,
                                "parameters": tool.parameters,
                            }
                        })
                    })
                    .collect(),
            );
        }
        let mut request = self.http.post(format!("{}/chat/completions", self.base_url)).json(&body);
        if let Some(key) = &self.api_key {
            request = request.bearer_auth(key);
        }
        if self.base_url.contains("openrouter.ai") {
            request = request.header("X-Title", "Pantheon");
        }
        let response = send_with_retry(request).await?;
        parse_reply(&response)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tool_calls_and_keeps_provider_fields() {
        let response = json!({
            "choices": [{"message": {
                "role": "assistant",
                "content": null,
                "reasoning_content": "pensando",
                "tool_calls": [{
                    "id": "c1",
                    "type": "function",
                    "function": {"name": "read_file", "arguments": "{\"path\": \"a.txt\"}"},
                    "extra_content": {"google": {"thought_signature": "sig"}}
                }]
            }}]
        });
        let reply = parse_reply(&response).unwrap();
        assert_eq!(reply.tool_calls.len(), 1);
        assert_eq!(reply.tool_calls[0].arguments["path"], "a.txt");
        assert_eq!(reply.raw["reasoning_content"], "pensando");
        assert_eq!(reply.raw["tool_calls"][0]["extra_content"]["google"]["thought_signature"], "sig");
        assert!(reply.raw["content"].is_null());
    }

    #[test]
    fn parses_plain_text_and_fills_missing_ids() {
        let response = json!({"choices": [{"message": {
            "content": [{"type": "text", "text": "olá"}],
            "tool_calls": [{"function": {"name": "list_dir", "arguments": ""}}]
        }}]});
        let reply = parse_reply(&response).unwrap();
        assert_eq!(reply.text, "olá");
        assert_eq!(reply.tool_calls[0].id, "call_0");
        assert_eq!(reply.raw["tool_calls"][0]["id"], "call_0");
        assert_eq!(reply.tool_calls[0].arguments, json!({}));
    }
}
