//! Tools API-backed members use to work on the computer: read, write and
//! edit files, list and search the project, run terminal commands (git, gh,
//! builds, tests), fetch web pages, and talk to the team.
//!
//! CLI-backed members (Claude Code, Codex) use their own built-in tools.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::llm::ToolSpec;
use crate::model::Autonomy;
use crate::util::{is_within_resolved, resolve_in, truncate_middle};

const MAX_OUTPUT_CHARS: usize = 30_000;

/// Which tools a run gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolSet {
    /// Inspect only: read, list, search, fetch, talk.
    ReadOnly,
    /// Everything, including writes and terminal commands.
    Full,
}

pub type TeamMessageSink = Arc<dyn Fn(String) + Send + Sync>;

#[derive(Clone)]
pub struct ToolContext {
    pub workspace: PathBuf,
    pub autonomy: Autonomy,
    pub team_message: Option<TeamMessageSink>,
    pub cancel: CancellationToken,
}

fn spec(name: &str, description: &str, parameters: Value) -> ToolSpec {
    ToolSpec { name: name.into(), description: description.into(), parameters }
}

pub fn tool_specs(set: ToolSet, with_team_message: bool) -> Vec<ToolSpec> {
    let mut specs = vec![
        spec(
            "read_file",
            "Read a text file. Lines are numbered. Use offset/limit for big files.",
            json!({"type": "object", "properties": {
                "path": {"type": "string", "description": "Path relative to the workspace, or absolute."},
                "offset": {"type": "integer", "description": "First line to read (1-based)."},
                "limit": {"type": "integer", "description": "How many lines to read (default 2000)."}
            }, "required": ["path"]}),
        ),
        spec(
            "list_dir",
            "List files and folders (respects .gitignore). Folders end with '/'.",
            json!({"type": "object", "properties": {
                "path": {"type": "string", "description": "Folder; defaults to the workspace."},
                "depth": {"type": "integer", "description": "How deep to go (default 2, max 6)."}
            }}),
        ),
        spec(
            "search",
            "Search file contents with a regular expression (respects .gitignore). Returns path:line: text.",
            json!({"type": "object", "properties": {
                "pattern": {"type": "string", "description": "Regular expression (Rust syntax)."},
                "path": {"type": "string", "description": "Folder or file to search; defaults to the workspace."},
                "glob": {"type": "string", "description": "Only files matching this glob, e.g. *.rs"},
                "case_insensitive": {"type": "boolean"}
            }, "required": ["pattern"]}),
        ),
        spec(
            "web_fetch",
            "Download a web page or API response and return its text.",
            json!({"type": "object", "properties": {
                "url": {"type": "string"}
            }, "required": ["url"]}),
        ),
    ];
    if set == ToolSet::Full {
        specs.extend([
            spec(
                "write_file",
                "Create or overwrite a file with the given content. Creates parent folders.",
                json!({"type": "object", "properties": {
                    "path": {"type": "string"},
                    "content": {"type": "string"}
                }, "required": ["path", "content"]}),
            ),
            spec(
                "edit_file",
                "Replace exact text in a file. old_text must match exactly once unless replace_all is true. Read the file first.",
                json!({"type": "object", "properties": {
                    "path": {"type": "string"},
                    "old_text": {"type": "string"},
                    "new_text": {"type": "string"},
                    "replace_all": {"type": "boolean"}
                }, "required": ["path", "old_text", "new_text"]}),
            ),
            spec(
                "run_command",
                if cfg!(windows) {
                    "Run a PowerShell command in the workspace (git, gh, cargo, npm, tests...). Returns exit code and output. Non-interactive: never start editors or prompts."
                } else {
                    "Run a shell command in the workspace (git, gh, cargo, npm, tests...). Returns exit code and output. Non-interactive: never start editors or prompts."
                },
                json!({"type": "object", "properties": {
                    "command": {"type": "string"},
                    "timeout_secs": {"type": "integer", "description": "Default 120, max 1800."}
                }, "required": ["command"]}),
            ),
        ]);
    }
    if with_team_message {
        specs.push(spec(
            "team_message",
            "Post a short message to the team channel (visible to the lead, teammates and the user): progress, questions, warnings about shared files.",
            json!({"type": "object", "properties": {
                "text": {"type": "string"}
            }, "required": ["text"]}),
        ));
    }
    specs
}

/// One-line description of a call, for the activity feed.
pub fn describe_call(name: &str, args: &Value) -> String {
    let arg = |key: &str| args.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    match name {
        "read_file" => format!("lendo {}", arg("path")),
        "list_dir" => format!("listando {}", if arg("path").is_empty() { ".".into() } else { arg("path") }),
        "search" => format!("buscando /{}/", arg("pattern")),
        "web_fetch" => format!("baixando {}", arg("url")),
        "write_file" => format!("escrevendo {}", arg("path")),
        "edit_file" => format!("editando {}", arg("path")),
        "run_command" => format!("$ {}", crate::util::one_line(&arg("command"), 160)),
        "team_message" => format!("mensagem: {}", crate::util::one_line(&arg("text"), 160)),
        other => format!("{other} {}", crate::util::truncate_end(&args.to_string(), 120)),
    }
}

/// Run a tool. Returns its output and whether it failed.
pub async fn execute(ctx: &ToolContext, name: &str, args: &Value) -> (String, bool) {
    let result = match name {
        "read_file" => read_file(ctx, args),
        "list_dir" => {
            let ctx = ctx.clone();
            let args = args.clone();
            blocking(move || list_dir(&ctx, &args)).await
        }
        "search" => {
            let ctx = ctx.clone();
            let args = args.clone();
            blocking(move || search(&ctx, &args)).await
        }
        "web_fetch" => web_fetch(args).await,
        "write_file" => write_file(ctx, args),
        "edit_file" => edit_file(ctx, args),
        "run_command" => run_command(ctx, args).await,
        "team_message" => team_message(ctx, args),
        other => Err(anyhow!("ferramenta desconhecida: {other}")),
    };
    match result {
        Ok(output) => (truncate_middle(&output, MAX_OUTPUT_CHARS), false),
        Err(err) => (format!("ERRO: {err:#}"), true),
    }
}

async fn blocking<F>(work: F) -> Result<String>
where
    F: FnOnce() -> Result<String> + Send + 'static,
{
    tokio::task::spawn_blocking(work).await.map_err(|err| anyhow!("tarefa interrompida: {err}"))?
}

fn str_arg<'a>(args: &'a Value, key: &str) -> Result<&'a str> {
    args.get(key).and_then(Value::as_str).ok_or_else(|| anyhow!("parâmetro obrigatório ausente: {key}"))
}

fn opt_str<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(Value::as_str).filter(|s| !s.trim().is_empty())
}

fn opt_u64(args: &Value, key: &str) -> Option<u64> {
    args.get(key).and_then(|v| v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse().ok())))
}

fn writable_path(ctx: &ToolContext, path: &str) -> Result<PathBuf> {
    let resolved = resolve_in(&ctx.workspace, path);
    if ctx.autonomy == Autonomy::Workspace && !is_within_resolved(&ctx.workspace, &resolved) {
        bail!(
            "autonomia restrita: só é permitido escrever dentro de {} (pedido: {})",
            ctx.workspace.display(),
            resolved.display()
        );
    }
    Ok(resolved)
}

fn read_file(ctx: &ToolContext, args: &Value) -> Result<String> {
    let path = resolve_in(&ctx.workspace, str_arg(args, "path")?);
    let bytes = std::fs::read(&path).with_context(|| format!("lendo {}", path.display()))?;
    if bytes.iter().take(8000).any(|&b| b == 0) {
        bail!("{} parece ser um arquivo binário ({} bytes)", path.display(), bytes.len());
    }
    let text = String::from_utf8_lossy(&bytes);
    let offset = opt_u64(args, "offset").unwrap_or(1).max(1) as usize;
    let limit = opt_u64(args, "limit").unwrap_or(2000).clamp(1, 10_000) as usize;
    let total = text.lines().count();
    let mut out = String::new();
    for (index, line) in text.lines().enumerate().skip(offset - 1).take(limit) {
        let line = crate::util::truncate_end(line, 2000);
        out.push_str(&format!("{:>6}\t{line}\n", index + 1));
    }
    if offset - 1 + limit < total {
        out.push_str(&format!("[... arquivo tem {total} linhas; use offset para continuar ...]\n"));
    }
    if out.is_empty() {
        out = "(arquivo vazio ou offset além do fim)".into();
    }
    Ok(out)
}

fn list_dir(ctx: &ToolContext, args: &Value) -> Result<String> {
    let root = resolve_in(&ctx.workspace, opt_str(args, "path").unwrap_or("."));
    if !root.is_dir() {
        bail!("{} não é uma pasta", root.display());
    }
    let depth = opt_u64(args, "depth").unwrap_or(2).clamp(1, 6) as usize;
    let mut lines = Vec::new();
    let walker = ignore::WalkBuilder::new(&root).max_depth(Some(depth)).hidden(false).build();
    for entry in walker.flatten() {
        if entry.depth() == 0 {
            continue;
        }
        let relative = entry.path().strip_prefix(&root).unwrap_or(entry.path());
        if relative.components().any(|c| c.as_os_str() == ".git") {
            continue;
        }
        let mut shown = relative.to_string_lossy().replace('\\', "/");
        if entry.file_type().is_some_and(|t| t.is_dir()) {
            shown.push('/');
        }
        lines.push(shown);
        if lines.len() >= 800 {
            lines.push("[... lista cortada em 800 entradas ...]".into());
            break;
        }
    }
    lines.sort();
    Ok(if lines.is_empty() { "(pasta vazia)".into() } else { lines.join("\n") })
}

fn search(ctx: &ToolContext, args: &Value) -> Result<String> {
    let pattern = str_arg(args, "pattern")?;
    let case_insensitive = args.get("case_insensitive").and_then(Value::as_bool).unwrap_or(false);
    let regex = regex::RegexBuilder::new(pattern).case_insensitive(case_insensitive).build()?;
    let root = resolve_in(&ctx.workspace, opt_str(args, "path").unwrap_or("."));
    let mut builder = ignore::WalkBuilder::new(&root);
    builder.hidden(false);
    if let Some(glob) = opt_str(args, "glob") {
        let mut overrides = ignore::overrides::OverrideBuilder::new(&root);
        overrides.add(glob)?;
        builder.overrides(overrides.build()?);
    }
    let base = if root.is_file() { root.parent().unwrap_or(&root).to_path_buf() } else { root.clone() };
    let mut hits = Vec::new();
    'files: for entry in builder.build().flatten() {
        if ctx.cancel.is_cancelled() {
            break;
        }
        if !entry.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        let path = entry.path();
        if path.components().any(|c| c.as_os_str() == ".git") {
            continue;
        }
        if std::fs::metadata(path).map(|m| m.len() > 2_000_000).unwrap_or(true) {
            continue;
        }
        let Ok(bytes) = std::fs::read(path) else { continue };
        if bytes.iter().take(8000).any(|&b| b == 0) {
            continue;
        }
        let text = String::from_utf8_lossy(&bytes);
        let shown = path.strip_prefix(&base).unwrap_or(path).to_string_lossy().replace('\\', "/");
        for (index, line) in text.lines().enumerate() {
            if regex.is_match(line) {
                hits.push(format!("{shown}:{}: {}", index + 1, crate::util::truncate_end(line.trim(), 300)));
                if hits.len() >= 300 {
                    hits.push("[... resultados cortados em 300 ...]".into());
                    break 'files;
                }
            }
        }
    }
    Ok(if hits.is_empty() { "(nenhum resultado)".into() } else { hits.join("\n") })
}

fn write_file(ctx: &ToolContext, args: &Value) -> Result<String> {
    let path = writable_path(ctx, str_arg(args, "path")?)?;
    let content = str_arg(args, "content")?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, content).with_context(|| format!("escrevendo {}", path.display()))?;
    Ok(format!("ok: {} ({} linhas)", path.display(), content.lines().count()))
}

fn edit_file(ctx: &ToolContext, args: &Value) -> Result<String> {
    let path = writable_path(ctx, str_arg(args, "path")?)?;
    let old_text = str_arg(args, "old_text")?;
    let new_text = str_arg(args, "new_text")?;
    let replace_all = args.get("replace_all").and_then(Value::as_bool).unwrap_or(false);
    if old_text.is_empty() {
        if path.exists() {
            bail!("old_text vazio só serve para criar um arquivo novo; {} já existe", path.display());
        }
        return write_file(ctx, &json!({"path": path.to_string_lossy(), "content": new_text}));
    }
    let original = std::fs::read_to_string(&path).with_context(|| format!("lendo {}", path.display()))?;
    // Models often send \n where a Windows file has \r\n; match either way.
    let crlf = original.contains("\r\n") && !old_text.contains("\r\n");
    let (old, new) = if crlf {
        (old_text.replace('\n', "\r\n"), new_text.replace('\n', "\r\n"))
    } else {
        (old_text.to_string(), new_text.to_string())
    };
    let count = original.matches(&old).count();
    let updated = match count {
        0 => bail!("old_text não encontrado em {}; leia o arquivo de novo e copie o trecho exato", path.display()),
        1 => original.replacen(&old, &new, 1),
        n if replace_all => {
            let _ = n;
            original.replace(&old, &new)
        }
        n => bail!("old_text aparece {n} vezes em {}; inclua mais contexto ou use replace_all", path.display()),
    };
    std::fs::write(&path, updated)?;
    Ok(format!("ok: {} ({} substituição(ões))", path.display(), if replace_all { count } else { 1 }))
}

fn team_message(ctx: &ToolContext, args: &Value) -> Result<String> {
    let text = str_arg(args, "text")?;
    match &ctx.team_message {
        Some(sink) => {
            sink(text.to_string());
            Ok("mensagem enviada ao time".into())
        }
        None => bail!("canal do time indisponível nesta etapa"),
    }
}

/// The shell members' commands run in.
pub fn shell_command(command: &str) -> (PathBuf, Vec<String>) {
    if cfg!(windows) {
        let shell = which::which("pwsh").unwrap_or_else(|_| PathBuf::from("powershell.exe"));
        (
            shell,
            vec![
                "-NoProfile".into(),
                "-NonInteractive".into(),
                "-ExecutionPolicy".into(),
                "Bypass".into(),
                "-Command".into(),
                command.into(),
            ],
        )
    } else {
        (PathBuf::from("sh"), vec!["-c".into(), command.into()])
    }
}

/// Keep child processes from flashing console windows when the app is a GUI.
pub fn hide_console(command: &mut tokio::process::Command) {
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}

async fn run_command(ctx: &ToolContext, args: &Value) -> Result<String> {
    let command = str_arg(args, "command")?;
    let timeout = opt_u64(args, "timeout_secs").unwrap_or(120).clamp(1, 1800);
    let (program, program_args) = shell_command(command);
    let mut child = tokio::process::Command::new(program);
    child
        .args(program_args)
        .current_dir(&ctx.workspace)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GH_PROMPT_DISABLED", "1")
        .env("GIT_PAGER", "cat")
        .env("PAGER", "cat")
        .kill_on_drop(true);
    hide_console(&mut child);
    let child = child.spawn().context("iniciando o terminal")?;
    let output = tokio::select! {
        output = tokio::time::timeout(Duration::from_secs(timeout), child.wait_with_output()) => match output {
            Ok(output) => output?,
            Err(_) => bail!("o comando passou de {timeout}s e foi encerrado"),
        },
        _ = ctx.cancel.cancelled() => bail!("cancelado pelo usuário"),
    };
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let mut text = format!("exit code: {}\n", output.status.code().map_or("?".into(), |c| c.to_string()));
    if !stdout.trim().is_empty() {
        text.push_str(&format!("--- stdout ---\n{}\n", truncate_middle(stdout.trim_end(), 20_000)));
    }
    if !stderr.trim().is_empty() {
        text.push_str(&format!("--- stderr ---\n{}\n", truncate_middle(stderr.trim_end(), 8_000)));
    }
    Ok(text)
}

async fn web_fetch(args: &Value) -> Result<String> {
    let url = str_arg(args, "url")?;
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        bail!("use uma URL http(s)");
    }
    let response = crate::llm::http_client().get(url).timeout(Duration::from_secs(45)).send().await?;
    let status = response.status();
    let is_html = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.contains("html"));
    let body = response.text().await?;
    let text = if is_html { html_to_text(&body) } else { body };
    Ok(format!("HTTP {status}\n\n{}", truncate_middle(&text, 25_000)))
}

/// Crude HTML → text: drop scripts, styles and tags, collapse blank space.
pub fn html_to_text(html: &str) -> String {
    static_regexes()
        .iter()
        .fold(html.to_string(), |text, (regex, replacement)| regex.replace_all(&text, *replacement).into_owned())
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn static_regexes() -> &'static [(regex::Regex, &'static str)] {
    static REGEXES: std::sync::OnceLock<Vec<(regex::Regex, &'static str)>> = std::sync::OnceLock::new();
    REGEXES.get_or_init(|| {
        vec![
            (
                regex::Regex::new(r"(?is)<(script|style|noscript|svg)[^>]*>.*?</(script|style|noscript|svg)>").unwrap(),
                " ",
            ),
            (regex::Regex::new(r"(?i)<br\s*/?>|</(p|div|li|h[1-6]|tr|section|article)>").unwrap(), "\n"),
            (regex::Regex::new(r"(?s)<[^>]+>").unwrap(), " "),
            (regex::Regex::new(r"[ \t]+").unwrap(), " "),
        ]
    })
}

/// Read a small text file if it exists (used for prompts).
pub fn read_optional(path: &Path, max_chars: usize) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut text = String::new();
    file.read_to_string(&mut text).ok()?;
    Some(truncate_middle(&text, max_chars))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context(dir: &Path, autonomy: Autonomy) -> ToolContext {
        ToolContext { workspace: dir.to_path_buf(), autonomy, team_message: None, cancel: CancellationToken::new() }
    }

    #[tokio::test]
    async fn write_edit_read_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = context(dir.path(), Autonomy::Full);
        let (out, err) = execute(&ctx, "write_file", &json!({"path": "src/a.txt", "content": "um\ndois\n"})).await;
        assert!(!err, "{out}");
        let (out, err) =
            execute(&ctx, "edit_file", &json!({"path": "src/a.txt", "old_text": "dois", "new_text": "três"})).await;
        assert!(!err, "{out}");
        let (out, err) = execute(&ctx, "read_file", &json!({"path": "src/a.txt"})).await;
        assert!(!err);
        assert!(out.contains("três"));
        let (out, _) = execute(&ctx, "search", &json!({"pattern": "tr.s"})).await;
        assert!(out.contains("src/a.txt:2"), "{out}");
        let (out, _) = execute(&ctx, "list_dir", &json!({})).await;
        assert!(out.contains("src/"), "{out}");
    }

    #[tokio::test]
    async fn edit_requires_unique_match() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = context(dir.path(), Autonomy::Full);
        std::fs::write(dir.path().join("a.txt"), "x x").unwrap();
        let (out, err) = execute(&ctx, "edit_file", &json!({"path": "a.txt", "old_text": "x", "new_text": "y"})).await;
        assert!(err);
        assert!(out.contains("2 vezes"));
        let (_, err) = execute(
            &ctx,
            "edit_file",
            &json!({"path": "a.txt", "old_text": "x", "new_text": "y", "replace_all": true}),
        )
        .await;
        assert!(!err);
        assert_eq!(std::fs::read_to_string(dir.path().join("a.txt")).unwrap(), "y y");
    }

    #[tokio::test]
    async fn workspace_autonomy_blocks_outside_writes() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = context(&dir.path().join("repo"), Autonomy::Workspace);
        let (out, err) = execute(&ctx, "write_file", &json!({"path": "../fora.txt", "content": "x"})).await;
        assert!(err);
        assert!(out.contains("autonomia restrita"));
    }

    #[tokio::test]
    async fn runs_shell_commands() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = context(dir.path(), Autonomy::Full);
        let (out, err) = execute(&ctx, "run_command", &json!({"command": "echo pantheon"})).await;
        assert!(!err, "{out}");
        assert!(out.contains("exit code: 0"));
        assert!(out.contains("pantheon"));
    }

    #[test]
    fn html_to_text_strips_markup() {
        let text = html_to_text("<html><script>x()</script><p>Olá&nbsp;mundo</p><div>b</div></html>");
        assert_eq!(text, "Olá mundo\nb");
    }
}
