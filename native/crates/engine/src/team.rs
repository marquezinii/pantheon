//! The engineering team orchestrator.
//!
//! One user request goes through:
//!
//! 1. **Plan** — the lead reads the request (and the project) and either
//!    answers directly or splits the work into tasks with owners and file scopes.
//! 2. **Debate** (optional) — when the approach is open, teammates propose,
//!    respond to each other, and the lead decides.
//! 3. **Execute** — tasks run in parallel; a member does one task at a time
//!    and tasks whose files overlap never run together.
//! 4. **Review** — the lead, accountable for the result, verifies every
//!    delivery, approves, sends work back, or adds tasks. Steps 3–4 repeat
//!    until the lead declares the request done or the round limit is hit.
//!
//! Messages the user sends while the team works reach the lead at the next
//! review; anything still unread when a run ends starts a new run.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard};

use anyhow::{Result, anyhow};
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

use crate::agent::{Activity, ActivitySink, AgentBackend, AgentRun};
use crate::config::{AppConfig, Member};
use crate::json_extract::{extract_json, strip_json_blocks};
use crate::model::{Author, FeedKind, RunState, Session, Task, TaskStatus};
use crate::prompts::{self, LeadPlan, ReviewDecision, TaskSpec};
use crate::tools::{TeamMessageSink, ToolSet};
use crate::util::{one_line, truncate_middle};

pub type Notify = Arc<dyn Fn() + Send + Sync>;

pub struct Team {
    pub session: Arc<Mutex<Session>>,
    config: AppConfig,
    backend: Arc<dyn AgentBackend>,
    notify: Notify,
    cancel: CancellationToken,
    persist: bool,
}

/// Lead steps get fewer tool calls than implementation work.
const LEAD_STEPS: usize = 40;
const WORKER_STEPS: usize = 80;

impl Team {
    pub fn new(
        session: Arc<Mutex<Session>>,
        config: AppConfig,
        backend: Arc<dyn AgentBackend>,
        notify: Notify,
        persist: bool,
    ) -> Arc<Self> {
        Arc::new(Team { session, config, backend, notify, cancel: CancellationToken::new(), persist })
    }

    /// Stop everything this run started.
    pub fn cancel(&self) {
        self.cancel.cancel();
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }

    fn lock(&self) -> MutexGuard<'_, Session> {
        self.session.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Change the session and tell the UI.
    fn with<R>(&self, change: impl FnOnce(&mut Session) -> R) -> R {
        let result = change(&mut self.lock());
        (self.notify)();
        result
    }

    fn save(&self) {
        if !self.persist {
            return;
        }
        let snapshot = self.lock().clone();
        if let Err(err) = crate::store::save_session(&snapshot) {
            eprintln!("omnigent: não foi possível salvar a sessão: {err:#}");
        }
    }

    fn post(&self, author: Author, kind: FeedKind, text: impl Into<String>) {
        let text = text.into();
        self.with(|s| s.post(author, kind, text));
    }

    fn set_state(&self, state: RunState) {
        self.with(|s| s.run_state = state);
    }

    fn member(&self, id: &str) -> Result<Member> {
        self.config.member(id).cloned().ok_or_else(|| anyhow!("o membro `{id}` não existe mais na equipe"))
    }

    /// Match what the lead wrote (an id or a name) to a member of this session.
    fn resolve_member(&self, session: &Session, text: &str) -> Option<String> {
        let wanted = text.trim().trim_matches('`').trim_start_matches('@');
        session
            .members
            .iter()
            .find(|id| {
                id.eq_ignore_ascii_case(wanted)
                    || self.config.member(id).is_some_and(|m| m.name.eq_ignore_ascii_case(wanted))
            })
            .cloned()
    }

    /// Run the user's pending messages through the team until none are left.
    pub async fn handle_turn(self: Arc<Self>) {
        loop {
            let has_unread = !self.lock().unread_by_lead.is_empty();
            if !has_unread || self.is_cancelled() {
                break;
            }
            if let Err(err) = self.clone().run_request().await {
                if self.is_cancelled() {
                    self.post(Author::System, FeedKind::Info, "Execução interrompida pelo usuário.");
                } else {
                    self.post(Author::System, FeedKind::Error, format!("{err:#}"));
                }
            }
            self.with(|s| {
                for task in &mut s.tasks {
                    if task.status == TaskStatus::Running {
                        task.status = TaskStatus::Cancelled;
                    }
                }
                s.activity.clear();
            });
        }
        if self.is_cancelled() {
            self.with(|s| s.unread_by_lead.clear());
        }
        self.set_state(RunState::Idle);
        self.save();
    }

    /// Run one member once.
    async fn ask(
        self: &Arc<Self>,
        member_id: &str,
        system: String,
        prompt: String,
        toolset: ToolSet,
        task_id: Option<String>,
    ) -> Result<String> {
        let member = self.member(member_id)?;
        let provider = self
            .config
            .provider(&member.provider)
            .cloned()
            .ok_or_else(|| anyhow!("{} usa um provedor que não existe mais", member.name))?;
        let api_key = if provider.kind.is_cli() { None } else { crate::secrets::api_key(&provider) };
        let (workspace, autonomy) = {
            let session = self.lock();
            (session.workspace.clone(), session.autonomy)
        };
        let activity: ActivitySink = {
            let team = Arc::downgrade(self);
            let member_id = member.id.clone();
            Arc::new(move |event: Activity| {
                let Some(team) = team.upgrade() else { return };
                team.with(|s| match event {
                    Activity::Tool(text) => {
                        s.activity.insert(member_id.clone(), text.clone());
                        s.post_for_task(Author::Member(member_id.clone()), FeedKind::Tool, text, task_id.clone());
                    }
                    Activity::Note(text) => {
                        s.activity.insert(member_id.clone(), format!("💬 {text}"));
                    }
                });
            })
        };
        let team_message: Option<TeamMessageSink> = (!provider.kind.is_cli()).then(|| {
            let team = Arc::downgrade(self);
            let member_id = member.id.clone();
            Arc::new(move |text: String| {
                if let Some(team) = team.upgrade() {
                    team.post(Author::Member(member_id.clone()), FeedKind::Chat, text);
                }
            }) as TeamMessageSink
        });
        self.with(|s| {
            s.activity.insert(member.id.clone(), "pensando…".into());
        });
        let run = AgentRun {
            member: member.clone(),
            provider,
            api_key,
            system,
            prompt,
            workspace,
            autonomy,
            toolset,
            activity,
            team_message,
            cancel: self.cancel.clone(),
            max_steps: if toolset == ToolSet::Full { WORKER_STEPS } else { LEAD_STEPS },
        };
        let result = self.backend.run(run).await;
        self.with(|s| {
            s.activity.remove(&member.id);
        });
        result
    }

    async fn run_request(self: Arc<Self>) -> Result<()> {
        // 1. Plan.
        self.set_state(RunState::Planning);
        let (lead_id, system, prompt) = {
            let mut session = self.lock();
            let unread = std::mem::take(&mut session.unread_by_lead);
            let lead = self.member(&session.lead)?;
            (
                lead.id.clone(),
                prompts::lead_system(&lead, &session),
                prompts::plan_prompt(&session, &self.config, &unread),
            )
        };
        (self.notify)();
        let answer = self.ask(&lead_id, system.clone(), prompt, ToolSet::ReadOnly, None).await?;
        let mut plan: LeadPlan = extract_json(&answer).unwrap_or_default();
        let reply = if plan.reply.trim().is_empty() { strip_json_blocks(&answer) } else { plan.reply.clone() };
        let kind = if plan.tasks.is_empty() && plan.debate.is_none() { FeedKind::Chat } else { FeedKind::Plan };
        if !reply.trim().is_empty() {
            self.post(Author::Member(lead_id.clone()), kind, reply);
        }

        // 2. Debate, when the lead asked for one.
        if let Some(debate) = plan.debate.take()
            && let Some(decided) = self.debate(&lead_id, &system, &debate.topic, &debate.participants).await?
        {
            plan = decided;
        }
        if plan.tasks.is_empty() {
            self.save();
            return Ok(());
        }
        self.add_tasks(plan.tasks);
        self.save();

        // 3 + 4. Execute and review until done.
        let max_rounds = self.lock().max_rounds.max(1);
        for round in 1..=max_rounds {
            self.set_state(RunState::Working);
            let delivered = self.execute_tasks().await;
            self.save();
            if self.is_cancelled() {
                return Err(anyhow!("cancelado"));
            }
            self.set_state(RunState::Reviewing);
            let review = self.review(&lead_id, &system, &delivered, max_rounds - round).await?;
            let pending_left = self.lock().tasks.iter().any(|t| t.status == TaskStatus::Pending);
            if review.done || !pending_left {
                let report = if review.final_report.trim().is_empty() {
                    review.summary.clone()
                } else {
                    review.final_report.clone()
                };
                if !report.trim().is_empty() {
                    self.post(Author::Member(lead_id.clone()), FeedKind::Final, report);
                }
                return Ok(());
            }
            if round == max_rounds {
                self.post(
                    Author::System,
                    FeedKind::Info,
                    format!(
                        "Limite de {max_rounds} rodadas atingido. Ainda há tarefas pendentes; \
                         mande uma mensagem para o time continuar."
                    ),
                );
            }
        }
        Ok(())
    }

    async fn debate(
        self: &Arc<Self>,
        lead_id: &str,
        lead_system: &str,
        topic: &str,
        requested: &[String],
    ) -> Result<Option<LeadPlan>> {
        let (participants, prompt) = {
            let session = self.lock();
            let mut participants: Vec<String> =
                requested.iter().filter_map(|p| self.resolve_member(&session, p)).collect();
            participants.dedup();
            if participants.is_empty() {
                participants = session.members.iter().filter(|m| *m != lead_id).cloned().collect();
            }
            let lead = self.member(lead_id)?;
            (participants, prompts::debate_prompt(&session, &self.config, &lead, topic))
        };
        if participants.is_empty() {
            return Ok(None);
        }
        self.set_state(RunState::Debating);
        self.post(Author::System, FeedKind::Info, format!("🗣️ Debate aberto: {topic}"));

        // Round one: proposals, in parallel.
        let proposals = self.debate_round(&participants, prompt, lead_id).await;
        let mut transcript = String::new();
        for (member_id, text) in &proposals {
            transcript.push_str(&format!("### Proposal from {member_id}\n{}\n\n", truncate_middle(text, 5000)));
        }

        // Round two: everyone answers everyone, when there is someone to answer.
        if proposals.len() >= 2 && !self.is_cancelled() {
            let rebuttal = prompts::rebuttal_prompt(topic, &transcript);
            let responses = self.debate_round(&participants, rebuttal, lead_id).await;
            for (member_id, text) in &responses {
                transcript.push_str(&format!("### Response from {member_id}\n{}\n\n", truncate_middle(text, 3000)));
            }
        }
        if self.is_cancelled() {
            return Err(anyhow!("cancelado"));
        }

        // The lead decides.
        self.set_state(RunState::Planning);
        let prompt = prompts::decide_prompt(&self.lock(), &self.config, topic, &transcript);
        let answer = self.ask(lead_id, lead_system.to_string(), prompt, ToolSet::ReadOnly, None).await?;
        let plan: LeadPlan = extract_json(&answer).unwrap_or_default();
        let reply = if plan.reply.trim().is_empty() { strip_json_blocks(&answer) } else { plan.reply.clone() };
        self.post(Author::Member(lead_id.to_string()), FeedKind::Decision, reply);
        Ok(Some(plan))
    }

    async fn debate_round(
        self: &Arc<Self>,
        participants: &[String],
        prompt: String,
        lead_id: &str,
    ) -> Vec<(String, String)> {
        let lead = match self.member(lead_id) {
            Ok(lead) => lead,
            Err(_) => return Vec::new(),
        };
        let mut set = JoinSet::new();
        for (order, member_id) in participants.iter().enumerate() {
            let Ok(member) = self.member(member_id) else { continue };
            let system = {
                let session = self.lock();
                if member.id == lead.id {
                    prompts::lead_system(&lead, &session)
                } else {
                    prompts::member_system(&member, &lead, &session, false)
                }
            };
            let team = self.clone();
            let prompt = prompt.clone();
            set.spawn(async move {
                let result = team.ask(&member.id, system, prompt, ToolSet::ReadOnly, None).await;
                (order, member.id, result)
            });
        }
        let mut answers = Vec::new();
        while let Some(joined) = set.join_next().await {
            let Ok((order, member_id, result)) = joined else { continue };
            match result {
                Ok(text) => {
                    self.post(Author::Member(member_id.clone()), FeedKind::Debate, text.clone());
                    answers.push((order, member_id, text));
                }
                Err(err) if !self.is_cancelled() => {
                    self.post(Author::Member(member_id), FeedKind::Error, format!("Não conseguiu opinar: {err:#}"));
                }
                Err(_) => {}
            }
        }
        answers.sort_by_key(|(order, _, _)| *order);
        answers.into_iter().map(|(_, id, text)| (id, text)).collect()
    }

    /// Turn the lead's task specs into board tasks with real ids.
    fn add_tasks(&self, specs: Vec<TaskSpec>) -> Vec<String> {
        self.with(|session| {
            let mut renamed: HashMap<String, String> = HashMap::new();
            let ids: Vec<String> = specs
                .iter()
                .map(|spec| {
                    let id = session.next_task_id();
                    if !spec.id.trim().is_empty() {
                        renamed.insert(spec.id.trim().to_uppercase(), id.clone());
                    }
                    id
                })
                .collect();
            let lead = session.lead.clone();
            for (spec, id) in specs.into_iter().zip(&ids) {
                let assignee = self.resolve_member(session, &spec.assignee).unwrap_or_else(|| lead.clone());
                let depends_on = spec
                    .depends_on
                    .iter()
                    .filter_map(|dep| {
                        let key = dep.trim().to_uppercase();
                        renamed.get(&key).cloned().or_else(|| session.task(&key).map(|t| t.id.clone()))
                    })
                    .filter(|dep| dep != id)
                    .collect();
                session.tasks.push(Task {
                    id: id.clone(),
                    title: spec.title,
                    description: spec.description,
                    assignee,
                    files: spec.files,
                    depends_on,
                    status: TaskStatus::Pending,
                    result: None,
                    feedback: None,
                    attempts: 0,
                });
            }
            ids
        })
    }

    /// Run every task that can run, as parallel as ownership allows.
    /// Returns the ids of the tasks that finished (delivered or failed).
    async fn execute_tasks(self: &Arc<Self>) -> Vec<String> {
        let mut running = JoinSet::new();
        let mut busy_members: HashSet<String> = HashSet::new();
        let mut busy_files: HashMap<String, Vec<String>> = HashMap::new();
        let mut finished = Vec::new();
        loop {
            if !self.is_cancelled() {
                let starts = self.with(|session| {
                    let mut starts = Vec::new();
                    let ready: Vec<usize> = (0..session.tasks.len())
                        .filter(|&i| {
                            let task = &session.tasks[i];
                            task.status == TaskStatus::Pending
                                && task
                                    .depends_on
                                    .iter()
                                    .all(|dep| session.task(dep).is_none_or(|d| d.status.satisfies_dependency()))
                        })
                        .collect();
                    for index in ready {
                        let task = session.tasks[index].clone();
                        if busy_members.contains(&task.assignee) {
                            continue;
                        }
                        if busy_files.values().any(|files| scopes_overlap(files, &task.files)) {
                            continue;
                        }
                        let Ok(member) = self.member(&task.assignee) else { continue };
                        let Ok(lead) = self.member(&session.lead) else { continue };
                        let has_team_tool = self.config.provider(&member.provider).is_some_and(|p| !p.kind.is_cli());
                        let system = if member.id == lead.id {
                            prompts::lead_system(&lead, session)
                        } else {
                            prompts::member_system(&member, &lead, session, has_team_tool)
                        };
                        let prompt = prompts::task_prompt(session, &self.config, &task);
                        busy_members.insert(task.assignee.clone());
                        busy_files.insert(task.id.clone(), task.files.clone());
                        session.tasks[index].status = TaskStatus::Running;
                        session.post_for_task(
                            Author::Member(member.id.clone()),
                            FeedKind::Task,
                            format!("▶ Começou **{}** — {}", task.id, task.title),
                            Some(task.id.clone()),
                        );
                        starts.push((task.id.clone(), member.id.clone(), system, prompt));
                    }
                    starts
                });
                for (task_id, member_id, system, prompt) in starts {
                    let team = self.clone();
                    running.spawn(async move {
                        let result = team.ask(&member_id, system, prompt, ToolSet::Full, Some(task_id.clone())).await;
                        (task_id, member_id, result)
                    });
                }
            }
            let Some(joined) = running.join_next().await else { break };
            let Ok((task_id, member_id, result)) = joined else { continue };
            busy_members.remove(&member_id);
            busy_files.remove(&task_id);
            finished.push(task_id.clone());
            let cancelled = self.is_cancelled();
            self.with(|session| {
                let Some(task) = session.task_mut(&task_id) else { return };
                let title = task.title.clone();
                match result {
                    Ok(report) => {
                        task.status = TaskStatus::Done;
                        task.result = Some(report.clone());
                        session.post_for_task(
                            Author::Member(member_id.clone()),
                            FeedKind::Task,
                            format!("✅ Entregou **{task_id}** — {title}\n\n{report}"),
                            Some(task_id.clone()),
                        );
                    }
                    Err(err) => {
                        task.status = if cancelled { TaskStatus::Cancelled } else { TaskStatus::Failed };
                        task.result = Some(format!("Falhou: {err:#}"));
                        if !cancelled {
                            session.post_for_task(
                                Author::Member(member_id.clone()),
                                FeedKind::Error,
                                format!("❌ **{task_id}** falhou: {err:#}"),
                                Some(task_id.clone()),
                            );
                        }
                    }
                }
            });
            self.save();
        }
        finished
    }

    async fn review(
        self: &Arc<Self>,
        lead_id: &str,
        lead_system: &str,
        delivered: &[String],
        rounds_left: u32,
    ) -> Result<ReviewDecision> {
        let workspace = self.lock().workspace.clone();
        let git = tokio::task::spawn_blocking(move || git_snapshot(&workspace)).await.ok().flatten();
        let prompt = {
            let mut session = self.lock();
            let unread = std::mem::take(&mut session.unread_by_lead);
            prompts::review_prompt(&session, &self.config, delivered, git.as_deref(), &unread, rounds_left)
        };
        let answer = self.ask(lead_id, lead_system.to_string(), prompt, ToolSet::Full, None).await?;
        let review: ReviewDecision = match extract_json(&answer) {
            Some(review) => review,
            None => {
                // No verdict we can read: show what the lead said and treat the round as reviewed.
                self.post(Author::Member(lead_id.to_string()), FeedKind::Review, strip_json_blocks(&answer));
                return Ok(ReviewDecision { done: true, ..Default::default() });
            }
        };
        self.apply_review(lead_id, &review);
        Ok(review)
    }

    fn apply_review(&self, lead_id: &str, review: &ReviewDecision) {
        let mut lines = Vec::new();
        self.with(|session| {
            for id in &review.approved {
                if let Some(task) = session.task_mut(id) {
                    task.status = TaskStatus::Approved;
                    lines.push(format!("✔ {} aprovada", task.id));
                }
            }
            for rework in &review.rework {
                let reassign = rework.assignee.as_deref().and_then(|who| self.resolve_member(session, who));
                if let Some(task) = session.task_mut(&rework.id) {
                    task.status = TaskStatus::Pending;
                    task.feedback = Some(rework.feedback.clone());
                    task.attempts += 1;
                    if let Some(member) = reassign {
                        task.assignee = member;
                    }
                    lines.push(format!("↺ {} volta para ajustes: {}", task.id, one_line(&rework.feedback, 160)));
                }
            }
        });
        if !review.new_tasks.is_empty() {
            let ids = self.add_tasks(review.new_tasks.clone());
            lines.push(format!("➕ novas tarefas: {}", ids.join(", ")));
        }
        let mut text = review.summary.trim().to_string();
        if !lines.is_empty() {
            text.push_str("\n\n");
            text.push_str(&lines.join("\n"));
        }
        if !text.trim().is_empty() {
            self.post(Author::Member(lead_id.to_string()), FeedKind::Review, text);
        }
    }
}

/// Whether two tasks' file scopes could touch the same files. Unscoped tasks
/// are trusted to stay out of each other's way.
pub fn scopes_overlap(a: &[String], b: &[String]) -> bool {
    let normalize = |path: &String| path.trim().replace('\\', "/").trim_matches('/').to_lowercase();
    a.iter().map(normalize).any(|left| {
        b.iter().map(normalize).any(|right| {
            left.is_empty()
                || right.is_empty()
                || left == "."
                || right == "."
                || left == right
                || right.starts_with(&format!("{left}/"))
                || left.starts_with(&format!("{right}/"))
        })
    })
}

/// `git status` and `git diff --stat` of the workspace, if it is a repository.
pub fn git_snapshot(workspace: &std::path::Path) -> Option<String> {
    let run = |args: &[&str]| -> Option<String> {
        let mut command = std::process::Command::new("git");
        command.args(args).current_dir(workspace);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
        }
        let output = command.output().ok()?;
        output.status.success().then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
    };
    let status = run(&["status", "--short"])?;
    let stat = run(&["diff", "--stat"]).unwrap_or_default();
    let text = format!("$ git status --short\n{status}\n\n$ git diff --stat\n{stat}");
    Some(truncate_middle(&text, 6000))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Member, ProviderConfig, ProviderKind};
    use async_trait::async_trait;

    #[test]
    fn scope_overlap_rules() {
        let s = |items: &[&str]| items.iter().map(|i| i.to_string()).collect::<Vec<_>>();
        assert!(scopes_overlap(&s(&["src"]), &s(&["src/main.rs"])));
        assert!(scopes_overlap(&s(&["src\\a.rs"]), &s(&["SRC/a.rs"])));
        assert!(!scopes_overlap(&s(&["src/a.rs"]), &s(&["src/b.rs"])));
        assert!(!scopes_overlap(&s(&[]), &s(&["src/b.rs"])));
        assert!(scopes_overlap(&s(&["."]), &s(&["x"])));
    }

    /// A backend that answers by role, recording every prompt it gets.
    struct Scripted {
        calls: Mutex<Vec<(String, String)>>,
    }

    #[async_trait]
    impl AgentBackend for Scripted {
        async fn run(&self, run: AgentRun) -> Result<String> {
            self.calls.lock().unwrap().push((run.member.id.clone(), run.prompt.clone()));
            let prompt = &run.prompt;
            if prompt.contains("## New message(s) from the user") {
                return Ok(r#"Plano:
```json
{"reply": "Vou dividir em duas partes.", "debate": {"topic": "Qual banco?", "participants": ["dev", "qa"]},
 "tasks": []}
```"#
                    .into());
            }
            if prompt.contains("## Design debate, second round") {
                return Ok(format!("{} concorda com SQLite.", run.member.id));
            }
            if prompt.contains("## Design debate") {
                return Ok(format!("{} propõe SQLite.", run.member.id));
            }
            if prompt.contains("## Debate: ") {
                return Ok(r#"Decidido: SQLite.
```json
{"reply": "Vamos de SQLite.", "debate": null, "tasks": [
  {"id": "A", "title": "Backend", "description": "faça", "assignee": "dev", "files": ["src/db"]},
  {"id": "B", "title": "Testes", "description": "teste", "assignee": "Qa", "files": ["tests"], "depends_on": ["A"]}
]}
```"#
                    .into());
            }
            if prompt.contains("## Your task: ") {
                if prompt.contains("The lead sent it back") {
                    return Ok("corrigido".into());
                }
                return Ok("feito".into());
            }
            if prompt.contains("## Review") {
                let reviews = self.calls.lock().unwrap().iter().filter(|(_, p)| p.contains("## Review")).count();
                if reviews == 1 {
                    return Ok(r#"```json
{"summary": "T1 ok, T2 precisa de ajuste", "approved": ["T1"], "rework": [{"id": "T2", "feedback": "cubra o erro"}], "done": false}
```"#
                        .into());
                }
                return Ok(r#"```json
{"summary": "tudo certo", "approved": ["T2"], "done": true, "final_report": "Pronto e verificado."}
```"#
                    .into());
            }
            Ok("?".into())
        }
    }

    fn config() -> AppConfig {
        let provider = ProviderConfig {
            id: "p".into(),
            name: "P".into(),
            kind: ProviderKind::OpenAiCompatible,
            base_url: "http://localhost".into(),
            api_key_env: String::new(),
            models: vec![],
            command: String::new(),
            enabled: true,
            needs_key: false,
            notes: String::new(),
        };
        let member = |id: &str, name: &str| Member {
            id: id.into(),
            name: name.into(),
            role: "dev".into(),
            provider: "p".into(),
            model: "m".into(),
            persona: String::new(),
        };
        AppConfig {
            providers: vec![provider],
            members: vec![member("lead", "Lead"), member("dev", "Dev"), member("qa", "QA")],
            default_lead: Some("lead".into()),
            last_workspace: None,
        }
    }

    #[tokio::test]
    async fn full_request_plans_debates_executes_and_reviews() {
        let dir = tempfile::tempdir().unwrap();
        let mut session =
            Session::new("t".into(), dir.path().to_path_buf(), "lead".into(), vec!["dev".into(), "qa".into()]);
        let id = session.post(Author::User, FeedKind::Chat, "Faça um app");
        session.unread_by_lead.push(id);
        let session = Arc::new(Mutex::new(session));
        let backend = Arc::new(Scripted { calls: Mutex::new(Vec::new()) });
        let team = Team::new(session.clone(), config(), backend.clone(), Arc::new(|| {}), false);
        team.clone().handle_turn().await;

        let session = session.lock().unwrap();
        assert_eq!(session.run_state, RunState::Idle);
        assert_eq!(session.tasks.len(), 2);
        assert_eq!(session.tasks[0].id, "T1");
        assert_eq!(session.tasks[1].assignee, "qa", "assignee matched by name, case-insensitive");
        assert_eq!(session.tasks[1].depends_on, vec!["T1".to_string()], "dependency renamed to the real id");
        assert!(session.tasks.iter().all(|t| t.status == TaskStatus::Approved));
        assert_eq!(session.tasks[1].attempts, 1);
        assert_eq!(session.tasks[1].result.as_deref(), Some("corrigido"));
        let kinds: Vec<FeedKind> = session.feed.iter().map(|i| i.kind).collect();
        assert!(kinds.contains(&FeedKind::Debate));
        assert!(kinds.contains(&FeedKind::Decision));
        assert!(kinds.contains(&FeedKind::Review));
        assert_eq!(session.feed.last().unwrap().kind, FeedKind::Final);
        assert!(session.unread_by_lead.is_empty());

        let calls = backend.calls.lock().unwrap();
        // plan + 2 proposals + 2 rebuttals + decision + T1 + T2 + review + T2 rework + review
        assert_eq!(calls.len(), 11, "{:#?}", calls.iter().map(|(m, _)| m).collect::<Vec<_>>());
        // T2 depends on T1, so the task prompt for T2 carries T1's result.
        assert!(calls.iter().any(|(m, p)| m == "qa" && p.contains("Result of T1")));
    }

    #[tokio::test]
    async fn plain_question_gets_a_direct_answer() {
        struct Answer;
        #[async_trait]
        impl AgentBackend for Answer {
            async fn run(&self, _run: AgentRun) -> Result<String> {
                Ok("É um projeto Rust.".into())
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new("t".into(), dir.path().to_path_buf(), "lead".into(), vec![]);
        let id = session.post(Author::User, FeedKind::Chat, "O que é isso?");
        session.unread_by_lead.push(id);
        let session = Arc::new(Mutex::new(session));
        Team::new(session.clone(), config(), Arc::new(Answer), Arc::new(|| {}), false).handle_turn().await;
        let session = session.lock().unwrap();
        assert!(session.tasks.is_empty());
        assert_eq!(session.feed.last().unwrap().text, "É um projeto Rust.");
        assert_eq!(session.feed.last().unwrap().kind, FeedKind::Chat);
    }
}
