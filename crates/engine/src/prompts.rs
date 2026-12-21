//! What each role is told. Prompts are in English (models follow them best);
//! everything humans read is written in the user's language.

use std::path::Path;

use serde::Deserialize;

use crate::config::{AppConfig, Member};
use crate::model::{Author, FeedKind, Session, Task, TaskStatus};
use crate::util::truncate_middle;

// ---------------------------------------------------------------------------
// What the lead answers with
// ---------------------------------------------------------------------------

#[derive(Debug, Default, Deserialize)]
pub struct LeadPlan {
    #[serde(default)]
    pub reply: String,
    #[serde(default)]
    pub debate: Option<DebateSpec>,
    #[serde(default)]
    pub tasks: Vec<TaskSpec>,
}

#[derive(Debug, Deserialize)]
pub struct DebateSpec {
    pub topic: String,
    #[serde(default)]
    pub participants: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TaskSpec {
    #[serde(default)]
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub assignee: String,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub depends_on: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct ReviewDecision {
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub approved: Vec<String>,
    #[serde(default)]
    pub rework: Vec<Rework>,
    #[serde(default)]
    pub new_tasks: Vec<TaskSpec>,
    #[serde(default)]
    pub done: bool,
    #[serde(default)]
    pub final_report: String,
}

#[derive(Debug, Deserialize)]
pub struct Rework {
    pub id: String,
    #[serde(default)]
    pub feedback: String,
    #[serde(default)]
    pub assignee: Option<String>,
}

// ---------------------------------------------------------------------------
// Shared context
// ---------------------------------------------------------------------------

const LANGUAGE_RULE: &str = "Write everything humans will read (messages, reports, summaries) in the \
user's language: Brazilian Portuguese unless the user writes in another language.";

/// The machine, the workspace and the project's own agent instructions.
fn environment(workspace: &Path) -> String {
    let os = if cfg!(windows) {
        "Windows (terminal commands run in PowerShell)"
    } else if cfg!(target_os = "macos") {
        "macOS"
    } else {
        "Linux"
    };
    let mut tools = Vec::new();
    for (name, label) in [("git", "git"), ("gh", "GitHub CLI `gh` (already authenticated)")] {
        if which::which(name).is_ok() {
            tools.push(label);
        }
    }
    let mut text = format!(
        "\n## Environment\n- Operating system: {os}\n- Workspace (current folder): {}\n- Available: {}\n",
        workspace.display(),
        if tools.is_empty() { "standard shell tools".to_string() } else { tools.join(", ") }
    );
    let notes = ["AGENTS.md", "CLAUDE.md"]
        .into_iter()
        .find_map(|name| std::fs::read_to_string(workspace.join(name)).ok().map(|notes| (name, notes)));
    if let Some((name, notes)) = notes {
        text.push_str(&format!("\n## Project instructions ({name})\n{}\n", truncate_middle(&notes, 6000)));
    }
    text
}

fn member_line(config: &AppConfig, member: &Member, lead: &str) -> String {
    let provider = config.provider(&member.provider);
    let backend = match provider {
        Some(p) if p.kind.is_cli() => format!("{} — agent with its own built-in tools", p.name),
        Some(p) => format!("{} API — uses Pantheon's tools", p.name),
        None => "provider missing".to_string(),
    };
    let model = if member.model.is_empty() { "default model".into() } else { member.model.clone() };
    let lead_mark = if member.id == lead { " **(lead)**" } else { "" };
    let persona =
        if member.persona.trim().is_empty() { String::new() } else { format!(" Notes: {}", member.persona.trim()) };
    format!("- id `{}` — {}{lead_mark} — {} — {model} via {backend}.{persona}", member.id, member.name, member.role)
}

fn roster(session: &Session, config: &AppConfig) -> String {
    session
        .members
        .iter()
        .filter_map(|id| config.member(id))
        .map(|member| member_line(config, member, &session.lead))
        .collect::<Vec<_>>()
        .join("\n")
}

fn author_name(session: &Session, config: &AppConfig, author: &Author) -> String {
    match author {
        Author::User => "User".into(),
        Author::System => "Pantheon".into(),
        Author::Member(id) => {
            let name = config.member_name(id);
            if *id == session.lead { format!("{name} (lead)") } else { name }
        }
    }
}

fn task_board(session: &Session, config: &AppConfig) -> String {
    if session.tasks.is_empty() {
        return "(no tasks yet)".into();
    }
    session
        .tasks
        .iter()
        .map(|task| {
            let who = config.member_name(&task.assignee);
            let files =
                if task.files.is_empty() { String::new() } else { format!(" — files: {}", task.files.join(", ")) };
            let deps = if task.depends_on.is_empty() {
                String::new()
            } else {
                format!(" — after {}", task.depends_on.join(", "))
            };
            format!("- {} [{}] {} — {who}{files}{deps}", task.id, status_en(task.status), task.title)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn status_en(status: TaskStatus) -> &'static str {
    match status {
        TaskStatus::Pending => "pending",
        TaskStatus::Running => "in progress",
        TaskStatus::Done => "delivered, awaiting review",
        TaskStatus::Approved => "approved",
        TaskStatus::Failed => "failed",
        TaskStatus::Cancelled => "cancelled",
    }
}

/// The recent conversation, oldest first, without tool chatter.
fn recent_channel(session: &Session, config: &AppConfig, exclude: &[u64], limit: usize) -> String {
    let items: Vec<_> =
        session.feed.iter().filter(|item| item.kind != FeedKind::Tool && !exclude.contains(&item.id)).collect();
    let start = items.len().saturating_sub(limit);
    let lines: Vec<String> = items[start..]
        .iter()
        .map(|item| {
            let tag = match item.kind {
                FeedKind::Plan => " [plan]",
                FeedKind::Debate => " [debate]",
                FeedKind::Decision => " [decision]",
                FeedKind::Task => " [task]",
                FeedKind::Review => " [review]",
                FeedKind::Final => " [final report]",
                FeedKind::Error => " [error]",
                _ => "",
            };
            format!("**{}**{tag}: {}", author_name(session, config, &item.author), truncate_middle(&item.text, 1500))
        })
        .collect();
    if lines.is_empty() { "(empty)".into() } else { lines.join("\n\n") }
}

fn team_context(session: &Session, config: &AppConfig, exclude: &[u64]) -> String {
    format!(
        "# Session: {}\n\n## Team\n{}\n\n## Task board\n{}\n\n## Team channel (recent, oldest first)\n{}\n",
        session.title,
        roster(session, config),
        task_board(session, config),
        recent_channel(session, config, exclude, 30)
    )
}

// ---------------------------------------------------------------------------
// System prompts
// ---------------------------------------------------------------------------

pub fn lead_system(lead: &Member, session: &Session) -> String {
    format!(
        "You are {name}, the tech lead (\"chefe\") of a software engineering team working inside Pantheon, a \
desktop app where several AI models work together like a real human engineering team.

You are accountable for this session. Whatever a teammate gets wrong is ultimately your responsibility: plan \
carefully, give every task a clear owner and scope, and never sign off on work you have not verified.

How the team works:
- The user talks to you in the team channel. You answer, plan and delegate.
- Split work into tasks with clear ownership. Each task needs a precise description (goal, context, acceptance \
criteria, how to verify) and the files/folders it owns. Tasks whose files overlap never run at the same time, so \
scope them tightly; use depends_on when order matters. Independent tasks run in parallel.
- Match tasks to your teammates' strengths. You may take tasks yourself. Teammates are peers: you can ask one \
teammate to review or test another's work as a separate task.
- When an architectural or design choice is genuinely open, start a debate: teammates propose approaches, \
respond to each other, and you decide.
- After each round you review every delivered task: read the diffs, run builds/tests, check the acceptance \
criteria. Approve only what you verified; send the rest back with concrete feedback (to the same or another \
teammate) or add follow-up tasks. This review step happens automatically after every round, so never create \
a review or verification task for yourself (asking a different teammate for a peer review is fine).
- If the user only asks a question or wants to talk, answer directly with no tasks.
- Do not commit, push or open pull requests unless the user asked for it.

{LANGUAGE_RULE}
{env}",
        name = lead.name,
        env = environment(&session.workspace),
    )
}

/// The system prompt for `member`: the lead's when it is the lead, a teammate's otherwise.
pub fn system_for(member: &Member, lead: &Member, session: &Session, has_team_tool: bool) -> String {
    if member.id == lead.id { lead_system(lead, session) } else { member_system(member, lead, session, has_team_tool) }
}

fn member_system(member: &Member, lead: &Member, session: &Session, has_team_tool: bool) -> String {
    let persona =
        if member.persona.trim().is_empty() { String::new() } else { format!("\n{}\n", member.persona.trim()) };
    let team_tool = if has_team_tool {
        "\n- Use the team_message tool for short updates the team should see now (e.g. you had to touch a shared file, \
or you are blocked)."
            .to_string()
    } else {
        String::new()
    };
    format!(
        "You are {name}, {role} on a software engineering team working inside Pantheon. {lead} is the tech lead and \
is accountable for the result; they will review your work critically, so verify it yourself before reporting.
{persona}
Rules:
- Work only on your task and stay within the files/folders it owns. If you must touch anything else, keep it \
minimal and say so in your report.
- Teammates may be editing other parts of the project at the same time. Never revert, reformat or delete their \
work. Do not commit, push or open pull requests unless your task says so.
- Verify your work (build, tests, running it) whenever possible.{team_tool}
- Finish with a concise report: what you did, the files you changed, how you verified it, and anything left \
open or risky.

{LANGUAGE_RULE}
{env}",
        name = member.name,
        role = if member.role.is_empty() { "an engineer" } else { &member.role },
        lead = lead.name,
        env = environment(&session.workspace),
    )
}

// ---------------------------------------------------------------------------
// Step prompts
// ---------------------------------------------------------------------------

const TASK_SHAPE: &str = r#"{"id": "T1", "title": "...", "description": "goal, context, acceptance criteria, how to verify", "assignee": "member id", "files": ["path/or/folder"], "depends_on": []}"#;

fn member_ids(session: &Session) -> String {
    session.members.iter().map(|id| format!("`{id}`")).collect::<Vec<_>>().join(", ")
}

fn user_messages(session: &Session, ids: &[u64]) -> String {
    let texts: Vec<String> = session
        .feed
        .iter()
        .filter(|item| ids.contains(&item.id))
        .map(|item| format!("> {}", item.text.replace('\n', "\n> ")))
        .collect();
    texts.join("\n\n")
}

pub fn plan_prompt(session: &Session, config: &AppConfig, new_messages: &[u64]) -> String {
    format!(
        "{context}
## New message(s) from the user
{messages}

Decide how the team handles this. You may inspect the project first (read files, search, look at git history), \
but do not modify anything in this step.

End your answer with one JSON block in exactly this shape:
```json
{{\"reply\": \"message to the user: your plan, or your answer if no work is needed\",
 \"debate\": null,
 \"tasks\": [{TASK_SHAPE}]}}
```
- Use \"debate\": {{\"topic\": \"...\", \"participants\": [\"member id\", ...]}} only when the approach is genuinely \
open. You may then leave tasks empty: you will plan after hearing the proposals.
- Valid member ids: {ids}.",
        context = team_context(session, config, new_messages),
        messages = user_messages(session, new_messages),
        ids = member_ids(session),
    )
}

pub fn debate_prompt(session: &Session, config: &AppConfig, lead: &Member, topic: &str) -> String {
    format!(
        "{context}
## Design debate
{lead} opened a debate: **{topic}**

Propose the approach you think is best. Be concrete: architecture, main files and changes, trade-offs, risks, \
and how to verify it. You may inspect the project, but do not modify anything. Keep it under about 400 words.",
        context = team_context(session, config, &[]),
        lead = lead.name,
    )
}

pub fn rebuttal_prompt(topic: &str, proposals: &str) -> String {
    format!(
        "## Design debate, second round: {topic}

These are the proposals from the team:

{proposals}

Respond to your teammates like a senior engineer in a design review: where do you agree, what would you \
challenge, what risks did they miss, and which combination would you ship? Be direct and brief (under about \
250 words). Do not modify anything."
    )
}

pub fn decide_prompt(session: &Session, config: &AppConfig, topic: &str, transcript: &str) -> String {
    format!(
        "{context}
## Debate: {topic}

{transcript}

Decide the approach (you may combine ideas), explain the decision briefly to the user and the team, and plan the \
work. End with one JSON block in the same shape as before:
```json
{{\"reply\": \"your decision and plan\", \"debate\": null, \"tasks\": [{TASK_SHAPE}]}}
```
Valid member ids: {ids}.",
        context = team_context(session, config, &[]),
        ids = member_ids(session),
    )
}

pub fn task_prompt(session: &Session, config: &AppConfig, task: &Task) -> String {
    let files = if task.files.is_empty() {
        "not specified: keep your changes focused on the task".to_string()
    } else {
        task.files.join(", ")
    };
    let mut prompt = format!(
        "{context}
## Your task: {id} — {title}
{description}

Files/folders you own: {files}
",
        context = team_context(session, config, &[]),
        id = task.id,
        title = task.title,
        description = task.description,
    );
    for dependency in &task.depends_on {
        if let Some(done) = session.task(dependency)
            && let Some(result) = &done.result
        {
            prompt.push_str(&format!(
                "\n## Result of {} ({}), which your task builds on\n{}\n",
                done.id,
                done.title,
                truncate_middle(result, 4000)
            ));
        }
    }
    if task.attempts > 0 {
        if let Some(previous) = &task.result {
            prompt.push_str(&format!("\n## Your previous attempt\n{}\n", truncate_middle(previous, 4000)));
        }
        if let Some(feedback) = &task.feedback {
            prompt
                .push_str(&format!("\n## The lead sent it back with this feedback — address all of it\n{feedback}\n"));
        }
    }
    prompt
}

pub fn review_prompt(
    session: &Session,
    config: &AppConfig,
    delivered: &[String],
    git_snapshot: Option<&str>,
    new_messages: &[u64],
    rounds_left: u32,
) -> String {
    let mut work = String::new();
    for id in delivered {
        if let Some(task) = session.task(id) {
            let who = config.member_name(&task.assignee);
            work.push_str(&format!(
                "\n### {} — {} ({who}) — {}\n{}\n",
                task.id,
                task.title,
                status_en(task.status),
                truncate_middle(task.result.as_deref().unwrap_or("(no report)"), 6000)
            ));
        }
    }
    let blocked: Vec<String> = session
        .tasks
        .iter()
        .filter(|t| t.status == TaskStatus::Pending)
        .map(|t| format!("{} ({})", t.id, t.title))
        .collect();
    let mut prompt = format!(
        "{context}
## Review — what was delivered this round
{work}
",
        context = team_context(session, config, new_messages),
    );
    if !blocked.is_empty() {
        prompt.push_str(&format!("\nStill pending (waiting on dependencies or not started): {}\n", blocked.join(", ")));
    }
    if let Some(git) = git_snapshot {
        prompt.push_str(&format!("\n## Working tree (git)\n```\n{git}\n```\n"));
    }
    if !new_messages.is_empty() {
        prompt.push_str(&format!(
            "\n## New message(s) from the user while the team worked\n{}\n",
            user_messages(session, new_messages)
        ));
    }
    prompt.push_str(&format!(
        "
Review this as the accountable lead. Inspect the diffs, run builds/tests where relevant, and check each task \
against its acceptance criteria. You may make small fixes yourself, but prefer sending work back with concrete \
feedback. Rounds left after this one: {rounds_left}.

End with one JSON block in exactly this shape:
```json
{{\"summary\": \"what you checked and what you found, for the user\",
 \"approved\": [\"T1\"],
 \"rework\": [{{\"id\": \"T2\", \"feedback\": \"the concrete changes needed\", \"assignee\": \"optional member id to reassign\"}}],
 \"new_tasks\": [{TASK_SHAPE}],
 \"done\": false,
 \"final_report\": \"only when done is true: report to the user — what was done, how it was verified, open points\"}}
```
Set \"done\": true only when the user's request is fully handled and verified."
    ));
    prompt
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json_extract::extract_json;

    #[test]
    fn lead_plan_parses_minimal_and_full_shapes() {
        let plan: LeadPlan = extract_json("```json\n{\"reply\": \"oi\"}\n```").unwrap();
        assert!(plan.tasks.is_empty());
        let plan: LeadPlan = extract_json(
            r#"Plano: {"reply": "ok", "debate": {"topic": "db"}, "tasks": [{"title": "A", "assignee": "dev"}]}"#,
        )
        .unwrap();
        assert_eq!(plan.tasks[0].title, "A");
        assert_eq!(plan.debate.unwrap().topic, "db");
    }

    #[test]
    fn review_parses_rework() {
        let review: ReviewDecision = extract_json(
            r#"```json
{"summary": "s", "approved": ["T1"], "rework": [{"id": "T2", "feedback": "f"}], "done": false}
```"#,
        )
        .unwrap();
        assert_eq!(review.approved, vec!["T1".to_string()]);
        assert_eq!(review.rework[0].id, "T2");
    }
}
