//! Session state shared between the orchestrator and the UI.

use std::collections::HashMap;
use std::path::PathBuf;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Who wrote a feed item.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Author {
    User,
    System,
    Member(String),
}

/// What kind of entry a feed item is; the UI styles each kind differently.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum FeedKind {
    /// Plain conversation.
    Chat,
    /// The lead's plan: how the work was split.
    Plan,
    /// A member's proposal during a design debate.
    Debate,
    /// The lead's decision after a debate.
    Decision,
    /// A task started or finished.
    Task,
    /// A tool call or other step a member took (shown compact).
    Tool,
    /// The lead's review of a round of work.
    Review,
    /// The final report for the user.
    Final,
    /// Something went wrong.
    Error,
    /// Status notes from Pantheon itself.
    Info,
}

/// One entry in the session's shared feed (the "team channel").
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FeedItem {
    pub id: u64,
    pub at: DateTime<Utc>,
    pub author: Author,
    pub kind: FeedKind,
    pub text: String,
    #[serde(default)]
    pub task_id: Option<String>,
}

/// Lifecycle of a task on the team board.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum TaskStatus {
    /// Waiting for its dependencies or for its assignee to be free.
    Pending,
    /// A member is working on it.
    Running,
    /// The member delivered; the lead has not reviewed it yet.
    Done,
    /// The lead reviewed and approved it.
    Approved,
    /// The member could not finish it.
    Failed,
    /// Stopped by the user.
    Cancelled,
}

impl TaskStatus {
    pub fn label(self) -> &'static str {
        match self {
            TaskStatus::Pending => "Na fila",
            TaskStatus::Running => "Em andamento",
            TaskStatus::Done => "Aguardando revisão",
            TaskStatus::Approved => "Aprovada",
            TaskStatus::Failed => "Falhou",
            TaskStatus::Cancelled => "Cancelada",
        }
    }

    /// Whether dependants may start once a dependency is in this state.
    pub fn satisfies_dependency(self) -> bool {
        matches!(self, TaskStatus::Done | TaskStatus::Approved)
    }
}

/// A unit of work on the team board.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub description: String,
    /// Member id of the person doing it.
    pub assignee: String,
    /// Files or folders this task owns; tasks whose scopes overlap never run at once.
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub depends_on: Vec<String>,
    pub status: TaskStatus,
    #[serde(default)]
    pub result: Option<String>,
    /// The lead's feedback when it sent the task back for rework.
    #[serde(default)]
    pub feedback: Option<String>,
    #[serde(default)]
    pub attempts: u32,
}

/// How much freedom members have on the computer.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum Autonomy {
    /// Members can read and write anywhere and run any command.
    #[default]
    Full,
    /// File writes stay inside the workspace; CLI agents run in their sandbox.
    Workspace,
}

impl Autonomy {
    pub fn label(self) -> &'static str {
        match self {
            Autonomy::Full => "Total (acesso livre ao computador)",
            Autonomy::Workspace => "Restrita à pasta do projeto",
        }
    }

    /// A few words for badges.
    pub fn short_label(self) -> &'static str {
        match self {
            Autonomy::Full => "autonomia total",
            Autonomy::Workspace => "restrita à pasta",
        }
    }
}

/// What the team is doing right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum RunState {
    #[default]
    Idle,
    Planning,
    Debating,
    Working,
    Reviewing,
}

impl RunState {
    pub fn label(self) -> &'static str {
        match self {
            RunState::Idle => "Ocioso",
            RunState::Planning => "Planejando",
            RunState::Debating => "Debatendo",
            RunState::Working => "Trabalhando",
            RunState::Reviewing => "Revisando",
        }
    }
}

/// A working session: one goal-driven conversation with a team in a folder.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Session {
    pub id: String,
    pub title: String,
    pub workspace: PathBuf,
    /// Member id of the lead ("chefe") accountable for this session.
    pub lead: String,
    /// Member ids of everyone on the team, lead included.
    pub members: Vec<String>,
    #[serde(default)]
    pub autonomy: Autonomy,
    /// How many execute → review rounds a single request may take.
    pub max_rounds: u32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    #[serde(default)]
    pub feed: Vec<FeedItem>,
    #[serde(default)]
    pub tasks: Vec<Task>,
    #[serde(default)]
    pub next_feed_id: u64,
    #[serde(default)]
    pub next_task_number: u32,
    /// User messages sent while the team was busy, not yet seen by the lead.
    #[serde(default)]
    pub unread_by_lead: Vec<u64>,
    #[serde(skip)]
    pub run_state: RunState,
    /// What each member is doing right now (member id → short description).
    #[serde(skip)]
    pub activity: HashMap<String, String>,
}

impl Session {
    pub fn new(title: String, workspace: PathBuf, lead: String, mut members: Vec<String>) -> Self {
        if !members.contains(&lead) {
            members.insert(0, lead.clone());
        }
        let now = Utc::now();
        Session {
            id: uuid::Uuid::new_v4().to_string(),
            title,
            workspace,
            lead,
            members,
            autonomy: Autonomy::Full,
            max_rounds: 4,
            created_at: now,
            updated_at: now,
            feed: Vec::new(),
            tasks: Vec::new(),
            next_feed_id: 1,
            next_task_number: 1,
            unread_by_lead: Vec::new(),
            run_state: RunState::Idle,
            activity: HashMap::new(),
        }
    }

    /// Append an item to the feed and return its id.
    pub fn post(&mut self, author: Author, kind: FeedKind, text: impl Into<String>) -> u64 {
        self.post_for_task(author, kind, text, None)
    }

    pub fn post_for_task(
        &mut self,
        author: Author,
        kind: FeedKind,
        text: impl Into<String>,
        task_id: Option<String>,
    ) -> u64 {
        let id = self.next_feed_id.max(1);
        self.next_feed_id = id + 1;
        self.updated_at = Utc::now();
        self.feed.push(FeedItem { id, at: self.updated_at, author, kind, text: text.into(), task_id });
        id
    }

    pub fn next_task_id(&mut self) -> String {
        let number = self.next_task_number.max(1);
        self.next_task_number = number + 1;
        format!("T{number}")
    }

    pub fn task(&self, id: &str) -> Option<&Task> {
        self.tasks.iter().find(|t| t.id.eq_ignore_ascii_case(id))
    }

    pub fn task_mut(&mut self, id: &str) -> Option<&mut Task> {
        self.tasks.iter_mut().find(|t| t.id.eq_ignore_ascii_case(id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_session_includes_lead_and_numbers_items() {
        let mut session = Session::new("t".into(), PathBuf::from("."), "lead".into(), vec!["dev".into()]);
        assert_eq!(session.members, vec!["lead".to_string(), "dev".to_string()]);
        assert_eq!(session.post(Author::User, FeedKind::Chat, "oi"), 1);
        assert_eq!(session.post(Author::System, FeedKind::Info, "x"), 2);
        assert_eq!(session.next_task_id(), "T1");
        assert_eq!(session.next_task_id(), "T2");
    }
}
