//! HTTP chat clients with tool calling.

pub mod anthropic;
pub mod openai;

use std::time::Duration;

use anyhow::{Result, bail};
use async_trait::async_trait;
use serde_json::Value;

/// A tool the model may call, described with a JSON Schema.
#[derive(Clone, Debug)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

#[derive(Clone, Debug)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: Value,
}

/// One message of a tool-calling conversation, provider-neutral.
#[derive(Clone, Debug)]
pub enum Msg {
    User(String),
    /// What the model said; `raw` is the provider's own message, replayed
    /// verbatim so provider-specific fields (reasoning, signatures) survive.
    Assistant {
        text: String,
        tool_calls: Vec<ToolCall>,
        raw: Value,
    },
    ToolResult {
        call_id: String,
        name: String,
        content: String,
        is_error: bool,
    },
}

#[derive(Clone, Debug)]
pub struct Reply {
    pub text: String,
    pub tool_calls: Vec<ToolCall>,
    pub raw: Value,
}

#[async_trait]
pub trait ChatModel: Send + Sync {
    async fn chat(&self, system: &str, messages: &[Msg], tools: &[ToolSpec]) -> Result<Reply>;
}

pub fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(600))
        .user_agent(concat!("Omnigent/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("HTTP client")
}

/// Send `request`, retrying rate limits and server errors with backoff.
pub(crate) async fn send_with_retry(request: reqwest::RequestBuilder) -> Result<Value> {
    let delays = [2u64, 6, 15];
    let mut attempt = 0;
    loop {
        let Some(this_try) = request.try_clone() else { bail!("a requisição não pode ser repetida") };
        let outcome = this_try.send().await;
        let retry_after = match outcome {
            Ok(response) => {
                let status = response.status();
                if status.is_success() {
                    return Ok(response.json::<Value>().await?);
                }
                let body = response.text().await.unwrap_or_default();
                let retryable = status.as_u16() == 429 || status.is_server_error();
                if !retryable || attempt >= delays.len() {
                    bail!("HTTP {status}: {}", crate::util::truncate_end(&body, 1200));
                }
                delays[attempt]
            }
            Err(err) => {
                if attempt >= delays.len() || !(err.is_timeout() || err.is_connect() || err.is_request()) {
                    return Err(err.into());
                }
                delays[attempt]
            }
        };
        tokio::time::sleep(Duration::from_secs(retry_after)).await;
        attempt += 1;
    }
}

/// List the model ids an OpenAI-compatible or Anthropic endpoint offers.
pub async fn list_models(base_url: &str, api_key: Option<&str>, anthropic: bool) -> Result<Vec<String>> {
    let url = format!("{}/models", base_url.trim_end_matches('/'));
    let mut request = http_client().get(url);
    if let Some(key) = api_key {
        request = if anthropic {
            request.header("x-api-key", key).header("anthropic-version", "2023-06-01")
        } else {
            request.bearer_auth(key)
        };
    }
    let value = send_with_retry(request).await?;
    let mut ids: Vec<String> = value["data"]
        .as_array()
        .or_else(|| value["models"].as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item["id"].as_str().or_else(|| item["name"].as_str()))
                .map(|id| id.trim_start_matches("models/").to_string())
                .collect()
        })
        .unwrap_or_default();
    ids.sort();
    ids.dedup();
    Ok(ids)
}
