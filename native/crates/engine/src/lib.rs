//! Omnigent engine.
//!
//! Everything that is not UI lives here:
//!
//! * [`config`]: AI providers (subscriptions via CLI and HTTP APIs) and the
//!   roster of team members built on top of them.
//! * [`secrets`]: API keys in the OS credential store.
//! * [`llm`]: HTTP chat clients (OpenAI-compatible and Anthropic) with tool calling.
//! * [`cli_agents`]: subscription agents driven through their official CLIs
//!   (Claude Code, Codex).
//! * [`tools`]: the tools API-backed members use to work on the computer
//!   (files, terminal, search, web).
//! * [`agent`]: runs one member on one prompt, whatever its backend.
//! * [`team`]: the engineering team orchestrator (plan, debate, execute, review).

pub mod agent;
pub mod cli_agents;
pub mod config;
pub mod json_extract;
pub mod llm;
pub mod model;
pub mod prompts;
pub mod secrets;
pub mod store;
pub mod team;
pub mod tools;
pub mod util;

pub use config::{AppConfig, Member, ProviderConfig, ProviderKind};
pub use model::{Author, Autonomy, FeedItem, FeedKind, RunState, Session, Task, TaskStatus};
pub use team::Team;
