//! Subscription agents driven through their official CLIs.
//!
//! A Claude or ChatGPT subscription cannot be called over HTTP, so Pantheon
//! runs `claude -p` and `codex exec` in the workspace, sends the prompt on
//! stdin and reads their JSON event stream. These agents bring their own
//! tools (files, terminal, web), so they work on the computer directly.

use std::path::{Path, PathBuf};
use std::process::Stdio;

use anyhow::{Context, Result, anyhow, bail};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio_util::sync::CancellationToken;

use crate::agent::{Activity, ActivitySink};
use crate::config::{ProviderConfig, ProviderKind};
use crate::model::Autonomy;
use crate::util::{cancelled, hide_console, one_line, truncate_end};

/// Find an executable. On Windows npm installs extensionless shell scripts
/// next to the `.cmd` shims, so real Windows launchers are tried first.
pub fn resolve_executable(command: &str) -> Result<PathBuf> {
    let path = Path::new(command);
    if path.is_absolute() && path.exists() {
        return Ok(path.to_path_buf());
    }
    if cfg!(windows) && path.extension().is_none() {
        for extension in ["exe", "cmd", "bat"] {
            if let Ok(found) = which::which(format!("{command}.{extension}")) {
                return Ok(found);
            }
        }
    }
    which::which(command).with_context(|| format!("`{command}` não foi encontrado no PATH"))
}

pub struct CliRun<'a> {
    pub provider: &'a ProviderConfig,
    pub model: &'a str,
    pub prompt: String,
    pub workspace: &'a Path,
    pub autonomy: Autonomy,
    /// Planning-only run (the lead's plan step): the CLI may read but not edit or run commands.
    pub read_only: bool,
    pub activity: ActivitySink,
    pub cancel: CancellationToken,
}

pub async fn run(cli: CliRun<'_>) -> Result<String> {
    match cli.provider.kind {
        ProviderKind::ClaudeCode => run_claude(cli).await,
        ProviderKind::Codex => run_codex(cli).await,
        other => bail!("{} não é um agente de CLI", other.label()),
    }
}

fn base_command(program: &Path, workspace: &Path) -> tokio::process::Command {
    let mut command = tokio::process::Command::new(program);
    command
        .current_dir(workspace)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GH_PROMPT_DISABLED", "1")
        .kill_on_drop(true);
    // Pantheon may itself be started from inside an agent session (e.g. a
    // Claude Code terminal). That session's variables would make the child CLI
    // think it is a nested sub-session and skip the user's own login.
    if std::env::var_os("CLAUDECODE").is_some() {
        for (key, _) in std::env::vars_os() {
            let key = key.to_string_lossy();
            if is_host_session_variable(&key) {
                command.env_remove(key.as_ref());
            }
        }
    }
    hide_console(&mut command);
    command
}

fn is_host_session_variable(key: &str) -> bool {
    // Settings a user may deliberately export for every Claude Code run.
    const USER_SETTINGS: [&str; 5] = [
        "CLAUDE_CODE_OAUTH_TOKEN",
        "CLAUDE_CODE_USE_BEDROCK",
        "CLAUDE_CODE_USE_VERTEX",
        "CLAUDE_CODE_GIT_BASH_PATH",
        "CLAUDE_CODE_MAX_OUTPUT_TOKENS",
    ];
    if USER_SETTINGS.contains(&key) {
        return false;
    }
    key == "CLAUDECODE"
        || key == "CLAUDE_PID"
        || key.starts_with("CLAUDE_CODE_")
        || key.starts_with("CLAUDE_AGENT_SDK_")
}

/// Stop a process and everything it started (`.cmd` shims spawn node).
async fn kill_tree(child: &mut tokio::process::Child) {
    #[cfg(windows)]
    if let Some(pid) = child.id() {
        let mut taskkill = tokio::process::Command::new("taskkill");
        taskkill.args(["/T", "/F", "/PID", &pid.to_string()]).stdout(Stdio::null()).stderr(Stdio::null());
        hide_console(&mut taskkill);
        let _ = taskkill.status().await;
    }
    let _ = child.kill().await;
}

/// Spawn, feed the prompt, and hand each stdout line to `on_line`.
async fn drive(
    mut command: tokio::process::Command,
    prompt: String,
    cancel: CancellationToken,
    mut on_line: impl FnMut(&str),
) -> Result<(bool, String)> {
    let mut child = command.spawn().context("iniciando o agente")?;
    let mut stdin = child.stdin.take().ok_or_else(|| anyhow!("sem stdin"))?;
    let stdout = child.stdout.take().ok_or_else(|| anyhow!("sem stdout"))?;
    let mut stderr = child.stderr.take().ok_or_else(|| anyhow!("sem stderr"))?;
    tokio::spawn(async move {
        let _ = stdin.write_all(prompt.as_bytes()).await;
        let _ = stdin.shutdown().await;
    });
    let stderr_task = tokio::spawn(async move {
        let mut text = String::new();
        let _ = stderr.read_to_string(&mut text).await;
        text
    });
    let mut lines = BufReader::new(stdout).lines();
    loop {
        tokio::select! {
            line = lines.next_line() => match line? {
                Some(line) => on_line(&line),
                None => break,
            },
            () = cancel.cancelled() => {
                kill_tree(&mut child).await;
                return Err(cancelled());
            }
        }
    }
    let status = tokio::select! {
        status = child.wait() => status?,
        () = cancel.cancelled() => {
            kill_tree(&mut child).await;
            return Err(cancelled());
        }
    };
    let stderr_text = stderr_task.await.unwrap_or_default();
    Ok((status.success(), stderr_text))
}

fn summarize_input(input: &Value) -> String {
    for key in ["command", "file_path", "path", "pattern", "url", "query", "description", "prompt"] {
        if let Some(value) = input.get(key).and_then(Value::as_str) {
            return one_line(value, 160);
        }
    }
    truncate_end(&input.to_string(), 120)
}

async fn run_claude(cli: CliRun<'_>) -> Result<String> {
    let program = resolve_executable(&cli.provider.command_or_default())?;
    let mut command = base_command(&program, cli.workspace);
    command.args(["-p", "--output-format", "stream-json", "--verbose"]);
    if !cli.model.trim().is_empty() {
        command.args(["--model", cli.model.trim()]);
    }
    if cli.read_only {
        // Headless default mode denies anything that needs approval; the shell and
        // edit tools are also denied outright (deny rules beat any project allow rule).
        command.args(["--permission-mode", "default", "--disallowedTools=Bash,Edit,MultiEdit,Write,NotebookEdit"]);
    } else {
        match cli.autonomy {
            Autonomy::Full => command.arg("--dangerously-skip-permissions"),
            Autonomy::Workspace => command.args(["--permission-mode", "acceptEdits"]),
        };
    }
    let activity = cli.activity.clone();
    let mut stream = ClaudeStream::default();
    let (ok, stderr) = drive(command, cli.prompt, cli.cancel.clone(), |line| stream.feed(line, &*activity)).await?;
    stream.finish(ok, &stderr)
}

/// What a `claude -p --output-format stream-json` run produced so far.
#[derive(Default)]
struct ClaudeStream {
    final_text: Option<String>,
    last_text: String,
    error: Option<String>,
}

impl ClaudeStream {
    fn feed(&mut self, line: &str, activity: &dyn Fn(Activity)) {
        let Ok(event) = serde_json::from_str::<Value>(line) else { return };
        match event["type"].as_str() {
            Some("assistant") => {
                for block in event["message"]["content"].as_array().into_iter().flatten() {
                    match block["type"].as_str() {
                        Some("text") => {
                            let text = block["text"].as_str().unwrap_or_default();
                            if !text.trim().is_empty() {
                                self.last_text = text.to_string();
                                activity(Activity::Note(one_line(text, 200)));
                            }
                        }
                        Some("tool_use") => {
                            let name = block["name"].as_str().unwrap_or("ferramenta");
                            activity(Activity::Tool(format!("{name}: {}", summarize_input(&block["input"]))));
                        }
                        _ => {}
                    }
                }
            }
            Some("result") => {
                if event["is_error"].as_bool().unwrap_or(false) {
                    self.error = Some(event["result"].as_str().unwrap_or("erro no Claude Code").to_string());
                } else if let Some(result) = event["result"].as_str() {
                    self.final_text = Some(result.to_string());
                }
            }
            _ => {}
        }
    }

    fn finish(self, ok: bool, stderr: &str) -> Result<String> {
        if let Some(error) = self.error {
            bail!("Claude Code: {error}");
        }
        match self.final_text.or_else(|| (!self.last_text.is_empty()).then_some(self.last_text)) {
            Some(text) => Ok(text),
            None if ok => Ok(String::new()),
            None => bail!("Claude Code terminou com erro: {}", truncate_end(stderr.trim(), 1500)),
        }
    }
}

async fn run_codex(cli: CliRun<'_>) -> Result<String> {
    let program = resolve_executable(&cli.provider.command_or_default())?;
    let last_message_file = std::env::temp_dir().join(format!("pantheon-codex-{}.txt", uuid::Uuid::new_v4()));
    let mut command = base_command(&program, cli.workspace);
    command.args(["exec", "--json", "--skip-git-repo-check", "--color", "never"]);
    command.arg("-C").arg(cli.workspace);
    command.arg("-o").arg(&last_message_file);
    if !cli.model.trim().is_empty() {
        command.args(["-m", cli.model.trim()]);
    }
    if cli.read_only {
        command.args(["-s", "read-only"]);
    } else {
        match cli.autonomy {
            Autonomy::Full => command.arg("--dangerously-bypass-approvals-and-sandbox"),
            Autonomy::Workspace => command.args(["-s", "workspace-write"]),
        };
    }
    command.arg("-");
    let activity = cli.activity.clone();
    let mut stream = CodexStream::default();
    let outcome = drive(command, cli.prompt, cli.cancel.clone(), |line| stream.feed(line, &*activity)).await;
    let written = std::fs::read_to_string(&last_message_file).ok();
    let _ = std::fs::remove_file(&last_message_file);
    let (ok, stderr) = outcome?;
    stream.finish(written, ok, &stderr)
}

/// What a `codex exec --json` run produced so far.
#[derive(Default)]
struct CodexStream {
    last_text: String,
    error: Option<String>,
}

impl CodexStream {
    fn feed(&mut self, line: &str, activity: &dyn Fn(Activity)) {
        let Ok(event) = serde_json::from_str::<Value>(line) else { return };
        let item = &event["item"];
        match (event["type"].as_str(), item["type"].as_str()) {
            (Some("item.started"), Some("command_execution")) => {
                let command = shell_payload(item["command"].as_str().unwrap_or(""));
                activity(Activity::Tool(format!("$ {}", one_line(&command, 160))));
            }
            (Some("item.completed"), Some("agent_message")) => {
                let text = item["text"].as_str().unwrap_or_default();
                if !text.trim().is_empty() {
                    self.last_text = text.to_string();
                    activity(Activity::Note(one_line(text, 200)));
                }
            }
            (Some("item.completed"), Some("file_change")) => {
                let files: Vec<&str> = item["changes"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|change| change["path"].as_str())
                    .collect();
                activity(Activity::Tool(format!("editou {}", files.join(", "))));
            }
            (Some("item.completed"), Some("mcp_tool_call")) => {
                activity(Activity::Tool(format!("mcp: {}", item["tool"].as_str().unwrap_or("?"))));
            }
            (Some("item.completed"), Some("web_search")) => {
                activity(Activity::Tool(format!("busca web: {}", item["query"].as_str().unwrap_or(""))));
            }
            (Some("turn.failed"), _) => {
                self.error = Some(event["error"]["message"].as_str().unwrap_or("falha no turno").to_string());
            }
            (Some("error"), _) => {
                self.error = Some(event["message"].as_str().unwrap_or("erro").to_string());
            }
            _ => {}
        }
    }

    /// The answer: the last-message file Codex wrote, else its last message, else its error.
    fn finish(self, written: Option<String>, ok: bool, stderr: &str) -> Result<String> {
        if let Some(text) = written.filter(|t| !t.trim().is_empty()) {
            return Ok(text);
        }
        if !self.last_text.is_empty() {
            return Ok(self.last_text);
        }
        if let Some(error) = self.error {
            bail!("Codex: {error}");
        }
        if ok { Ok(String::new()) } else { bail!("Codex terminou com erro: {}", truncate_end(stderr.trim(), 1500)) }
    }
}

/// The command a shell wrapper runs (`pwsh.exe -Command '...'`, `bash -lc '...'`),
/// or the whole text when there is no wrapper.
fn shell_payload(command: &str) -> String {
    for marker in [" -Command ", " -c ", " -lc "] {
        if let Some(index) = command.find(marker) {
            let payload = command[index + marker.len()..].trim();
            let unquoted = payload
                .strip_prefix('\'')
                .and_then(|p| p.strip_suffix('\''))
                .or_else(|| payload.strip_prefix('"').and_then(|p| p.strip_suffix('"')))
                .unwrap_or(payload);
            return unquoted.to_string();
        }
    }
    command.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrubs_host_session_markers_but_keeps_user_settings() {
        assert!(is_host_session_variable("CLAUDECODE"));
        assert!(is_host_session_variable("CLAUDE_CODE_SESSION_ID"));
        assert!(is_host_session_variable("CLAUDE_AGENT_SDK_VERSION"));
        assert!(!is_host_session_variable("CLAUDE_CODE_OAUTH_TOKEN"));
        assert!(!is_host_session_variable("ANTHROPIC_API_KEY"));
        assert!(!is_host_session_variable("PATH"));
    }

    #[test]
    fn parses_claude_stream_json() {
        let lines = [
            r#"{"type":"system","subtype":"init","session_id":"s"}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Vou ler o arquivo."},{"type":"tool_use","id":"t","name":"Read","input":{"file_path":"src/a.rs"}}]}}"#,
            r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t","content":"..."}]}}"#,
            "não é json",
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Pronto."}]}}"#,
            r#"{"type":"result","subtype":"success","is_error":false,"result":"Relatório final"}"#,
        ];
        let seen = std::sync::Mutex::new(Vec::new());
        let sink = |activity: Activity| seen.lock().unwrap().push(format!("{activity:?}"));
        let mut stream = ClaudeStream::default();
        for line in lines {
            stream.feed(line, &sink);
        }
        assert_eq!(stream.finish(true, "").unwrap(), "Relatório final");
        let seen = seen.into_inner().unwrap();
        assert!(seen.iter().any(|s| s.contains("Read: src/a.rs")), "{seen:?}");
        assert!(seen.iter().any(|s| s.contains("Vou ler o arquivo.")));
    }

    #[test]
    fn claude_errors_and_fallbacks() {
        let mut failed = ClaudeStream::default();
        failed.feed(r#"{"type":"result","is_error":true,"result":"Not logged in"}"#, &|_| {});
        assert!(failed.finish(true, "").unwrap_err().to_string().contains("Not logged in"));

        let mut no_result = ClaudeStream::default();
        no_result.feed(r#"{"type":"assistant","message":{"content":[{"type":"text","text":"parcial"}]}}"#, &|_| {});
        assert_eq!(no_result.finish(false, "").unwrap(), "parcial");

        assert!(ClaudeStream::default().finish(false, "boom").unwrap_err().to_string().contains("boom"));
    }

    #[test]
    fn parses_codex_json_events() {
        let lines = [
            r#"{"type":"thread.started","thread_id":"t"}"#,
            r#"{"type":"item.started","item":{"type":"command_execution","command":"pwsh.exe -Command 'cargo test'"}}"#,
            r#"{"type":"item.completed","item":{"type":"file_change","changes":[{"path":"src/a.rs"},{"path":"src/b.rs"}]}}"#,
            r#"{"type":"item.completed","item":{"type":"agent_message","text":"Feito."}}"#,
        ];
        let seen = std::sync::Mutex::new(Vec::new());
        let sink = |activity: Activity| seen.lock().unwrap().push(format!("{activity:?}"));
        let mut stream = CodexStream::default();
        for line in lines {
            stream.feed(line, &sink);
        }
        let seen = seen.into_inner().unwrap();
        assert!(seen.iter().any(|s| s.contains("$ cargo test")), "{seen:?}");
        assert!(seen.iter().any(|s| s.contains("editou src/a.rs, src/b.rs")), "{seen:?}");
        assert_eq!(stream.finish(Some("Relatório".into()), true, "").unwrap(), "Relatório");
    }

    #[test]
    fn codex_errors_and_fallbacks() {
        let mut stream = CodexStream::default();
        stream.feed(r#"{"type":"item.completed","item":{"type":"agent_message","text":"parcial"}}"#, &|_| {});
        assert_eq!(stream.finish(Some("  ".into()), false, "").unwrap(), "parcial");

        let mut failed = CodexStream::default();
        failed.feed(r#"{"type":"turn.failed","error":{"message":"limite de uso"}}"#, &|_| {});
        assert!(failed.finish(None, false, "").unwrap_err().to_string().contains("limite de uso"));

        assert!(CodexStream::default().finish(None, false, "boom").unwrap_err().to_string().contains("boom"));
    }

    #[test]
    fn unwraps_shell_commands() {
        assert_eq!(shell_payload(r#""C:\\pwsh.exe" -Command 'python -m unittest'"#), "python -m unittest");
        assert_eq!(shell_payload("/bin/bash -lc 'ls -la'"), "ls -la");
        assert_eq!(shell_payload("git status"), "git status");
    }

    #[test]
    fn summarizes_tool_inputs() {
        assert_eq!(summarize_input(&serde_json::json!({"command": "cargo test\nmore"})), "cargo test");
        assert_eq!(summarize_input(&serde_json::json!({"file_path": "src/a.rs"})), "src/a.rs");
    }
}
