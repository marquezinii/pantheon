//! Providers (where a model comes from) and members (who is on the team).
//!
//! A *provider* is a way to reach models: a subscription driven through its
//! official CLI (Claude Code, Codex) or an HTTP API (Anthropic, or any
//! OpenAI-compatible endpoint such as DeepSeek, xAI Grok, Gemini, OpenRouter,
//! OpenCode Zen, Nous/Hermes, Groq or a local Ollama).
//!
//! A *member* is a teammate: a name, a role, and a provider + model.

use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::util::{slugify, write_json_atomic};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum ProviderKind {
    /// The Claude Code CLI, using the user's Claude subscription (or its own login).
    ClaudeCode,
    /// The Codex CLI, using the user's ChatGPT subscription (or its own login).
    Codex,
    /// Anthropic's Messages API with an API key.
    Anthropic,
    /// Any OpenAI-compatible `/chat/completions` endpoint.
    OpenAiCompatible,
}

impl ProviderKind {
    pub const ALL: [ProviderKind; 4] =
        [ProviderKind::ClaudeCode, ProviderKind::Codex, ProviderKind::Anthropic, ProviderKind::OpenAiCompatible];

    pub fn label(self) -> &'static str {
        match self {
            ProviderKind::ClaudeCode => "Claude Code (assinatura, via CLI)",
            ProviderKind::Codex => "Codex (assinatura, via CLI)",
            ProviderKind::Anthropic => "API Anthropic",
            ProviderKind::OpenAiCompatible => "API compatível com OpenAI",
        }
    }

    /// CLI agents bring their own tools; API agents use Pantheon's.
    pub fn is_cli(self) -> bool {
        matches!(self, ProviderKind::ClaudeCode | ProviderKind::Codex)
    }

    pub fn default_command(self) -> &'static str {
        match self {
            ProviderKind::ClaudeCode => "claude",
            ProviderKind::Codex => "codex",
            _ => "",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProviderConfig {
    pub id: String,
    pub name: String,
    pub kind: ProviderKind,
    /// Base URL for API providers, e.g. `https://api.deepseek.com/v1`.
    #[serde(default)]
    pub base_url: String,
    /// Environment variable read for the API key when none is stored.
    #[serde(default)]
    pub api_key_env: String,
    /// Known model ids (fetched from the provider or typed by the user).
    #[serde(default)]
    pub models: Vec<String>,
    /// Executable for CLI providers; empty means the default (`claude`, `codex`).
    #[serde(default)]
    pub command: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Whether the provider needs an API key at all (a local Ollama does not).
    #[serde(default = "default_true")]
    pub needs_key: bool,
    #[serde(default)]
    pub notes: String,
}

fn default_true() -> bool {
    true
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(ToString::to_string).collect()
}

impl ProviderConfig {
    /// An enabled provider of `kind` that needs an API key, with no models listed yet.
    pub fn new(id: &str, name: &str, kind: ProviderKind) -> Self {
        ProviderConfig {
            id: id.into(),
            name: name.into(),
            kind,
            base_url: String::new(),
            api_key_env: String::new(),
            models: Vec::new(),
            command: String::new(),
            enabled: true,
            needs_key: true,
            notes: String::new(),
        }
    }

    /// A preset for an OpenAI-compatible endpoint.
    fn api(id: &str, name: &str, base_url: &str, env: &str, models: &[&str], notes: &str) -> Self {
        ProviderConfig {
            base_url: base_url.into(),
            api_key_env: env.into(),
            models: strings(models),
            notes: notes.into(),
            ..ProviderConfig::new(id, name, ProviderKind::OpenAiCompatible)
        }
    }

    /// A preset for a subscription CLI, which logs in on its own.
    fn cli(id: &str, name: &str, kind: ProviderKind, models: &[&str], notes: &str) -> Self {
        ProviderConfig {
            models: strings(models),
            needs_key: false,
            notes: notes.into(),
            ..ProviderConfig::new(id, name, kind)
        }
    }

    pub fn command_or_default(&self) -> String {
        if self.command.trim().is_empty() {
            self.kind.default_command().to_string()
        } else {
            self.command.trim().to_string()
        }
    }
}

/// Providers offered out of the box. URLs and models are editable in the app;
/// "Buscar modelos" refreshes the model list from the provider itself.
pub fn provider_presets() -> Vec<ProviderConfig> {
    vec![
        ProviderConfig::cli(
            "claude-code",
            "Claude Code (assinatura)",
            ProviderKind::ClaudeCode,
            &["opus", "sonnet", "haiku", "claude-opus-5-5", "claude-sonnet-5-5", "claude-fable-5-2"],
            "Usa o login do Claude Code instalado (rode `claude` uma vez para entrar).",
        ),
        ProviderConfig::cli(
            "codex",
            "Codex (assinatura ChatGPT)",
            ProviderKind::Codex,
            &[""],
            "Usa o login do Codex CLI (rode `codex login`). Modelo vazio = padrão da conta.",
        ),
        ProviderConfig {
            base_url: "https://api.anthropic.com/v1".into(),
            api_key_env: "ANTHROPIC_API_KEY".into(),
            models: strings(&["claude-opus-5-5", "claude-sonnet-5-5", "claude-haiku-5-5"]),
            ..ProviderConfig::new("anthropic", "Anthropic API", ProviderKind::Anthropic)
        },
        ProviderConfig::api("openai", "OpenAI API", "https://api.openai.com/v1", "OPENAI_API_KEY", &[], ""),
        ProviderConfig::api(
            "deepseek",
            "DeepSeek",
            "https://api.deepseek.com/v1",
            "DEEPSEEK_API_KEY",
            &["deepseek-chat", "deepseek-reasoner"],
            "",
        ),
        ProviderConfig::api("xai", "xAI Grok", "https://api.x.ai/v1", "XAI_API_KEY", &[], ""),
        ProviderConfig::api(
            "gemini",
            "Google Gemini",
            "https://generativelanguage.googleapis.com/v1beta/openai",
            "GEMINI_API_KEY",
            &[],
            "Endpoint compatível com OpenAI do Gemini.",
        ),
        ProviderConfig::api(
            "openrouter",
            "OpenRouter",
            "https://openrouter.ai/api/v1",
            "OPENROUTER_API_KEY",
            &[],
            "Modelos terminados em `:free` são gratuitos.",
        ),
        ProviderConfig::api(
            "opencode-zen",
            "OpenCode Zen",
            "https://opencode.ai/zen/v1",
            "OPENCODE_API_KEY",
            &[],
            "Inclui modelos gratuitos do OpenCode.",
        ),
        ProviderConfig::api(
            "nous",
            "Nous Research (Hermes)",
            "https://inference-api.nousresearch.com/v1",
            "NOUS_API_KEY",
            &[],
            "",
        ),
        ProviderConfig::api("groq", "Groq", "https://api.groq.com/openai/v1", "GROQ_API_KEY", &[], ""),
        ProviderConfig {
            needs_key: false,
            ..ProviderConfig::api(
                "ollama",
                "Ollama (local)",
                "http://localhost:11434/v1",
                "",
                &[],
                "Modelos locais e gratuitos.",
            )
        },
    ]
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Member {
    pub id: String,
    pub name: String,
    /// Short role, e.g. "Tech lead", "Backend", "QA".
    pub role: String,
    /// Provider id.
    pub provider: String,
    /// Model id; empty means the provider's default (CLI providers only).
    #[serde(default)]
    pub model: String,
    /// Extra instructions describing strengths or working style.
    #[serde(default)]
    pub persona: String,
}

impl Member {
    pub fn display(&self) -> String {
        if self.model.is_empty() { self.name.clone() } else { format!("{} ({})", self.name, self.model) }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct AppConfig {
    #[serde(default)]
    pub providers: Vec<ProviderConfig>,
    #[serde(default)]
    pub members: Vec<Member>,
    /// Member id preselected as lead in new sessions.
    #[serde(default)]
    pub default_lead: Option<String>,
    /// Folder preselected for new sessions.
    #[serde(default)]
    pub last_workspace: Option<PathBuf>,
}

impl AppConfig {
    /// First-run configuration: every preset provider, plus members for the
    /// subscription CLIs found on this machine.
    pub fn first_run() -> Self {
        let providers = provider_presets();
        let mut members = Vec::new();
        if which::which("claude").is_ok() {
            members.push(Member {
                id: "opus".into(),
                name: "Opus".into(),
                role: "Tech lead / arquiteto".into(),
                provider: "claude-code".into(),
                model: "opus".into(),
                persona: "Forte em arquitetura, revisão de código e raciocínio difícil.".into(),
            });
            members.push(Member {
                id: "sonnet".into(),
                name: "Sonnet".into(),
                role: "Engenheiro full-stack".into(),
                provider: "claude-code".into(),
                model: "sonnet".into(),
                persona: "Rápido e cuidadoso na implementação.".into(),
            });
        }
        if which::which("codex").is_ok() {
            members.push(Member {
                id: "codex".into(),
                name: "Codex".into(),
                role: "Engenheiro de implementação".into(),
                provider: "codex".into(),
                model: String::new(),
                persona: "Bom em implementação e testes, executa comandos no terminal.".into(),
            });
        }
        let default_lead = members.first().map(|m| m.id.clone());
        AppConfig { providers, members, default_lead, last_workspace: None }
    }

    pub fn provider(&self, id: &str) -> Option<&ProviderConfig> {
        self.providers.iter().find(|p| p.id == id)
    }

    pub fn member(&self, id: &str) -> Option<&Member> {
        self.members.iter().find(|m| m.id == id)
    }

    /// The member's display name, or the bare id when it is no longer on the team.
    pub fn member_name(&self, id: &str) -> String {
        self.member(id).map_or_else(|| id.to_string(), |m| m.name.clone())
    }

    /// A member id derived from `name` that no other member uses.
    pub fn unique_member_id(&self, name: &str) -> String {
        unique_id(&slugify(name), |candidate| self.members.iter().any(|m| m.id == candidate))
    }

    pub fn unique_provider_id(&self, name: &str) -> String {
        unique_id(&slugify(name), |candidate| self.providers.iter().any(|p| p.id == candidate))
    }

    pub fn load() -> Result<Self> {
        let path = config_path();
        if !path.exists() {
            let config = AppConfig::first_run();
            config.save()?;
            return Ok(config);
        }
        let text = std::fs::read_to_string(&path).with_context(|| format!("lendo {}", path.display()))?;
        let mut config: AppConfig =
            serde_json::from_str(&text).with_context(|| format!("interpretando {}", path.display()))?;
        // Offer presets added in newer versions without touching the user's own entries.
        for preset in provider_presets() {
            if config.provider(&preset.id).is_none() {
                config.providers.push(preset);
            }
        }
        Ok(config)
    }

    pub fn save(&self) -> Result<()> {
        write_json_atomic(&config_path(), self)
    }
}

fn unique_id(base: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(base) {
        return base.to_string();
    }
    (2..).map(|n| format!("{base}-{n}")).find(|c| !taken(c)).expect("infinite iterator")
}

/// Root folder for Pantheon's own files. `PANTHEON_HOME` overrides it.
pub fn home_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("PANTHEON_HOME")
        && !custom.trim().is_empty()
    {
        return PathBuf::from(custom);
    }
    directories::ProjectDirs::from("ai", "Pantheon", "Pantheon")
        .map(|dirs| dirs.data_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from(".pantheon"))
}

fn config_path() -> PathBuf {
    home_dir().join("config.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_have_unique_ids() {
        let presets = provider_presets();
        let mut ids: Vec<_> = presets.iter().map(|p| p.id.clone()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), presets.len());
    }

    #[test]
    fn unique_member_ids() {
        let mut config = AppConfig::default();
        config.members.push(Member {
            id: "opus".into(),
            name: "Opus".into(),
            role: String::new(),
            provider: "x".into(),
            model: String::new(),
            persona: String::new(),
        });
        assert_eq!(config.unique_member_id("Opus"), "opus-2");
        assert_eq!(config.unique_member_id("DeepSeek"), "deepseek");
    }
}
