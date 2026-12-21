//! Anthropic Messages API client.

use anyhow::{Result, bail};
use async_trait::async_trait;
use serde_json::{Value, json};

use super::{ChatModel, Msg, Reply, ToolCall, ToolSpec, http_client, send_with_retry};

pub struct AnthropicClient {
    http: reqwest::Client,
    base_url: String,
    api_key: String,
    model: String,
}

impl AnthropicClient {
    pub fn new(base_url: &str, api_key: String, model: &str) -> Self {
        let base_url = if base_url.trim().is_empty() { "https://api.anthropic.com/v1" } else { base_url };
        AnthropicClient {
            http: http_client(),
            base_url: base_url.trim_end_matches('/').to_string(),
            api_key,
            model: model.to_string(),
        }
    }
}

/// Convert neutral messages to Anthropic's shape: tool results become
/// `tool_result` blocks, grouped into one user turn per assistant turn.
pub(crate) fn build_messages(messages: &[Msg]) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    let mut pending_results: Vec<Value> = Vec::new();
    let flush = |out: &mut Vec<Value>, pending: &mut Vec<Value>| {
        if !pending.is_empty() {
            out.push(json!({"role": "user", "content": std::mem::take(pending)}));
        }
    };
    for message in messages {
        match message {
            Msg::ToolResult { call_id, content, is_error, .. } => pending_results.push(json!({
                "type": "tool_result",
                "tool_use_id": call_id,
                "content": content,
                "is_error": is_error,
            })),
            Msg::User(text) => {
                flush(&mut out, &mut pending_results);
                out.push(json!({"role": "user", "content": text}));
            }
            Msg::Assistant { raw, .. } => {
                flush(&mut out, &mut pending_results);
                out.push(raw.clone());
            }
        }
    }
    flush(&mut out, &mut pending_results);
    out
}

pub(crate) fn parse_reply(response: &Value) -> Result<Reply> {
    let Some(blocks) = response["content"].as_array() else {
        bail!("resposta sem `content`: {}", crate::util::truncate_end(&response.to_string(), 600));
    };
    let mut text = String::new();
    let mut tool_calls = Vec::new();
    for block in blocks {
        match block["type"].as_str() {
            Some("text") => text.push_str(block["text"].as_str().unwrap_or_default()),
            Some("tool_use") => tool_calls.push(ToolCall {
                id: block["id"].as_str().unwrap_or_default().to_string(),
                name: block["name"].as_str().unwrap_or_default().to_string(),
                arguments: block["input"].clone(),
            }),
            _ => {}
        }
    }
    Ok(Reply { text, tool_calls, raw: json!({"role": "assistant", "content": blocks}) })
}

#[async_trait]
impl ChatModel for AnthropicClient {
    async fn chat(&self, system: &str, messages: &[Msg], tools: &[ToolSpec]) -> Result<Reply> {
        let mut body = json!({
            "model": self.model,
            "max_tokens": 16000,
            "system": system,
            "messages": build_messages(messages),
        });
        if !tools.is_empty() {
            body["tools"] = Value::Array(
                tools
                    .iter()
                    .map(|tool| {
                        json!({"name": tool.name, "description": tool.description, "input_schema": tool.parameters})
                    })
                    .collect(),
            );
        }
        let request = self
            .http
            .post(format!("{}/messages", self.base_url))
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", "2023-06-01")
            .json(&body);
        let response = send_with_retry(request).await?;
        parse_reply(&response)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_tool_results_after_assistant_turn() {
        let messages = vec![
            Msg::User("oi".into()),
            Msg::Assistant {
                text: String::new(),
                tool_calls: vec![],
                raw: json!({"role": "assistant", "content": [{"type": "tool_use", "id": "a", "name": "x", "input": {}}]}),
            },
            Msg::ToolResult { call_id: "a".into(), name: "x".into(), content: "1".into(), is_error: false },
            Msg::ToolResult { call_id: "b".into(), name: "x".into(), content: "2".into(), is_error: true },
        ];
        let built = build_messages(&messages);
        assert_eq!(built.len(), 3);
        assert_eq!(built[2]["content"].as_array().unwrap().len(), 2);
        assert_eq!(built[2]["content"][1]["is_error"], true);
    }

    #[test]
    fn parses_text_and_tool_use() {
        let response = json!({"content": [
            {"type": "text", "text": "vou ler"},
            {"type": "tool_use", "id": "t1", "name": "read_file", "input": {"path": "a"}}
        ]});
        let reply = parse_reply(&response).unwrap();
        assert_eq!(reply.text, "vou ler");
        assert_eq!(reply.tool_calls[0].name, "read_file");
    }
}
