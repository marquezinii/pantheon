//! Run one team member on one prompt, whatever its backend.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Result, bail};
use async_trait::async_trait;
use tokio_util::sync::CancellationToken;

use crate::cli_agents;
use crate::config::{Member, ProviderConfig, ProviderKind};
use crate::llm::anthropic::AnthropicClient;
use crate::llm::openai::OpenAiClient;
use crate::llm::{ChatModel, Msg};
use crate::model::Autonomy;
use crate::tools::{self, TeamMessageSink, ToolContext, ToolSet};

/// Something a member did while working, streamed to the UI.
#[derive(Clone, Debug)]
pub enum Activity {
    /// A tool call or command.
    Tool(String),
    /// Intermediate text the member wrote.
    Note(String),
}

pub type ActivitySink = Arc<dyn Fn(Activity) + Send + Sync>;

/// Everything needed to run a member once.
#[derive(Clone)]
pub struct AgentRun {
    pub member: Member,
    pub provider: ProviderConfig,
    pub api_key: Option<String>,
    /// Instructions about who the member is and how the team works.
    pub system: String,
    /// The actual request for this run.
    pub prompt: String,
    pub workspace: PathBuf,
    pub autonomy: Autonomy,
    pub toolset: ToolSet,
    pub activity: ActivitySink,
    pub team_message: Option<TeamMessageSink>,
    pub cancel: CancellationToken,
    pub max_steps: usize,
}

/// Runs members. The real one dispatches on the provider; tests script it.
#[async_trait]
pub trait AgentBackend: Send + Sync {
    async fn run(&self, run: AgentRun) -> Result<String>;
}

pub struct DefaultBackend;

#[async_trait]
impl AgentBackend for DefaultBackend {
    async fn run(&self, run: AgentRun) -> Result<String> {
        if !run.provider.enabled {
            bail!("o provedor {} está desativado", run.provider.name);
        }
        if run.provider.kind.is_cli() {
            // CLI agents take one prompt; their own system prompt stays in place,
            // so our team instructions travel at the top of the prompt.
            let prompt = format!("{}\n\n---\n\n{}", run.system, run.prompt);
            return cli_agents::run(cli_agents::CliRun {
                provider: &run.provider,
                model: &run.member.model,
                prompt,
                workspace: &run.workspace,
                autonomy: run.autonomy,
                read_only: run.toolset == ToolSet::ReadOnly,
                activity: run.activity.clone(),
                cancel: run.cancel.clone(),
            })
            .await;
        }
        run_api_agent(run).await
    }
}

fn chat_model(run: &AgentRun) -> Result<Box<dyn ChatModel>> {
    if run.member.model.trim().is_empty() {
        bail!("{} não tem modelo definido; escolha um em Equipe", run.member.name);
    }
    if run.provider.needs_key && run.api_key.is_none() {
        bail!(
            "o provedor {} não tem chave de API; adicione em Provedores{}",
            run.provider.name,
            if run.provider.api_key_env.is_empty() {
                String::new()
            } else {
                format!(" ou defina {}", run.provider.api_key_env)
            }
        );
    }
    Ok(match run.provider.kind {
        ProviderKind::Anthropic => Box::new(AnthropicClient::new(
            &run.provider.base_url,
            run.api_key.clone().unwrap_or_default(),
            &run.member.model,
        )),
        ProviderKind::OpenAiCompatible => {
            Box::new(OpenAiClient::new(&run.provider.base_url, run.api_key.clone(), &run.member.model))
        }
        other => bail!("{} não é um provedor de API", other.label()),
    })
}

/// Keep the conversation under a size budget by blanking the oldest tool outputs.
fn compact(messages: &mut [Msg], budget_chars: usize) {
    let size = |m: &Msg| match m {
        Msg::User(t) => t.len(),
        Msg::Assistant { raw, .. } => raw.to_string().len(),
        Msg::ToolResult { content, .. } => content.len(),
    };
    let mut total: usize = messages.iter().map(size).sum();
    // Never touch the last few messages: the model is working with them.
    let protected = messages.len().saturating_sub(6);
    for message in messages.iter_mut().take(protected) {
        if total <= budget_chars {
            break;
        }
        if let Msg::ToolResult { content, .. } = message
            && content.len() > 200
        {
            total -= content.len();
            *content = "[saída antiga omitida para economizar contexto; rode a ferramenta de novo se precisar]".into();
            total += content.len();
        }
    }
}

/// The tool-calling loop for API members.
async fn run_api_agent(run: AgentRun) -> Result<String> {
    let model = chat_model(&run)?;
    let specs = tools::tool_specs(run.toolset, run.team_message.is_some());
    let context = ToolContext {
        workspace: run.workspace.clone(),
        autonomy: run.autonomy,
        team_message: run.team_message.clone(),
        cancel: run.cancel.clone(),
    };
    let mut messages = vec![Msg::User(run.prompt.clone())];
    for _ in 0..run.max_steps.max(1) {
        compact(&mut messages, 350_000);
        let reply = tokio::select! {
            reply = model.chat(&run.system, &messages, &specs) => reply?,
            _ = run.cancel.cancelled() => bail!("cancelado pelo usuário"),
        };
        if reply.tool_calls.is_empty() {
            return Ok(reply.text);
        }
        if !reply.text.trim().is_empty() {
            (run.activity)(Activity::Note(crate::util::one_line(&reply.text, 200)));
        }
        let calls = reply.tool_calls.clone();
        messages.push(Msg::Assistant { text: reply.text, tool_calls: reply.tool_calls, raw: reply.raw });
        for call in calls {
            if run.cancel.is_cancelled() {
                bail!("cancelado pelo usuário");
            }
            (run.activity)(Activity::Tool(tools::describe_call(&call.name, &call.arguments)));
            let (content, is_error) = tools::execute(&context, &call.name, &call.arguments).await;
            messages.push(Msg::ToolResult { call_id: call.id, name: call.name, content, is_error });
        }
    }
    messages.push(Msg::User(
        "Você atingiu o limite de passos. Pare de usar ferramentas e dê agora sua resposta final, \
         dizendo o que ficou pronto e o que falta."
            .into(),
    ));
    let reply = model.chat(&run.system, &messages, &[]).await?;
    Ok(reply.text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn compact_blanks_old_tool_results_only() {
        let mut messages = vec![Msg::User("x".into())];
        for i in 0..10 {
            messages.push(Msg::ToolResult {
                call_id: i.to_string(),
                name: "read_file".into(),
                content: "y".repeat(1000),
                is_error: false,
            });
        }
        messages.push(Msg::Assistant { text: String::new(), tool_calls: vec![], raw: json!({}) });
        compact(&mut messages, 5000);
        let blanked = messages
            .iter()
            .filter(|m| matches!(m, Msg::ToolResult { content, .. } if content.starts_with('[')))
            .count();
        assert!(blanked > 0);
        // The newest results are untouched.
        assert!(matches!(&messages[10], Msg::ToolResult { content, .. } if content.len() == 1000));
    }

    /// A one-shot fake OpenAI-compatible server: answers each request with the
    /// next canned body and records what it received.
    async fn fake_openai(bodies: Vec<serde_json::Value>) -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let record = seen.clone();
        tokio::spawn(async move {
            for body in bodies {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut buffer = Vec::new();
                let mut chunk = [0u8; 8192];
                loop {
                    let read = socket.read(&mut chunk).await.unwrap();
                    buffer.extend_from_slice(&chunk[..read]);
                    let text = String::from_utf8_lossy(&buffer).to_string();
                    if let Some(split) = text.find("\r\n\r\n") {
                        let length = text[..split]
                            .lines()
                            .find_map(|l| {
                                l.to_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|v| v.trim().parse::<usize>().unwrap())
                            })
                            .unwrap_or(0);
                        if buffer.len() >= split + 4 + length {
                            record.lock().unwrap().push(text[split + 4..].to_string());
                            break;
                        }
                    }
                    if read == 0 {
                        break;
                    }
                }
                let payload = body.to_string();
                let response = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{payload}",
                    payload.len()
                );
                socket.write_all(response.as_bytes()).await.unwrap();
                socket.shutdown().await.ok();
            }
        });
        (url, seen)
    }

    #[tokio::test]
    async fn api_agent_runs_tools_over_http() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("hello.txt"), "olá do arquivo").unwrap();
        let (url, seen) = fake_openai(vec![
            json!({"choices": [{"message": {"role": "assistant", "content": null, "tool_calls": [
                {"id": "c1", "type": "function", "function": {"name": "read_file", "arguments": "{\"path\": \"hello.txt\"}"}}
            ]}}]}),
            json!({"choices": [{"message": {"role": "assistant", "content": "Li o arquivo: olá do arquivo"}}]}),
        ])
        .await;
        let provider = crate::config::ProviderConfig {
            id: "fake".into(),
            name: "Fake".into(),
            kind: ProviderKind::OpenAiCompatible,
            base_url: url,
            api_key_env: String::new(),
            models: vec![],
            command: String::new(),
            enabled: true,
            needs_key: false,
            notes: String::new(),
        };
        let member = Member {
            id: "dev".into(),
            name: "Dev".into(),
            role: String::new(),
            provider: "fake".into(),
            model: "fake-model".into(),
            persona: String::new(),
        };
        let tools_seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = tools_seen.clone();
        let run = AgentRun {
            member,
            provider,
            api_key: None,
            system: "sistema".into(),
            prompt: "leia hello.txt".into(),
            workspace: dir.path().to_path_buf(),
            autonomy: Autonomy::Full,
            toolset: ToolSet::Full,
            activity: std::sync::Arc::new(move |a| sink.lock().unwrap().push(format!("{a:?}"))),
            team_message: None,
            cancel: CancellationToken::new(),
            max_steps: 5,
        };
        let answer = DefaultBackend.run(run).await.unwrap();
        assert_eq!(answer, "Li o arquivo: olá do arquivo");
        assert!(tools_seen.lock().unwrap().iter().any(|t| t.contains("lendo hello.txt")));
        let requests = seen.lock().unwrap();
        assert_eq!(requests.len(), 2);
        let second: serde_json::Value = serde_json::from_str(&requests[1]).unwrap();
        let messages = second["messages"].as_array().unwrap();
        let tool_message = messages.iter().find(|m| m["role"] == "tool").unwrap();
        assert_eq!(tool_message["tool_call_id"], "c1");
        assert!(tool_message["content"].as_str().unwrap().contains("olá do arquivo"));
        assert_eq!(second["model"], "fake-model");
        assert!(second["tools"].as_array().unwrap().iter().any(|t| t["function"]["name"] == "run_command"));
    }
}
