//! Pantheon without the window: run a request through a team from the terminal.
//!
//! ```text
//! pantheon-cli run --workspace C:\projeto [--lead opus] [--members opus,codex] [--rounds 3] "tarefa"
//! pantheon-cli members
//! ```
//! Uses the same configuration (members, providers, keys) as the app, and
//! saves the session so it shows up in the app afterwards.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use pantheon_engine::agent::DefaultBackend;
use pantheon_engine::model::{Author, Autonomy, FeedKind, RunState, Session};
use pantheon_engine::util::truncate_end;
use pantheon_engine::{AppConfig, Team, store};

fn usage() -> ! {
    eprintln!(
        "uso:\n  pantheon-cli run --workspace <pasta> [--lead <id>] [--members a,b] [--rounds N] [--restricted] \"tarefa\"\n  pantheon-cli members"
    );
    std::process::exit(2);
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("members") => list_members(),
        Some("run") => run(&args[1..]).await,
        _ => usage(),
    }
}

fn list_members() -> Result<()> {
    let config = AppConfig::load()?;
    for member in &config.members {
        let provider = config.provider(&member.provider).map(|p| p.name.as_str()).unwrap_or("?");
        let lead = if config.default_lead.as_deref() == Some(member.id.as_str()) { " (chefe padrão)" } else { "" };
        println!("{:<14} {} — {} — {provider} {}{lead}", member.id, member.name, member.role, member.model);
    }
    Ok(())
}

async fn run(args: &[String]) -> Result<()> {
    let mut workspace = std::env::current_dir()?;
    let mut lead: Option<String> = None;
    let mut members: Option<Vec<String>> = None;
    let mut rounds = 3;
    let mut restricted = false;
    let mut message = Vec::new();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--workspace" | "-w" => workspace = PathBuf::from(iter.next().context("falta a pasta")?),
            "--lead" => lead = iter.next().cloned(),
            "--members" => {
                members = iter.next().map(|m| m.split(',').map(|s| s.trim().to_string()).collect());
            }
            "--rounds" => rounds = iter.next().context("falta o número")?.parse()?,
            "--restricted" => restricted = true,
            other => message.push(other.to_string()),
        }
    }
    let message = message.join(" ");
    if message.trim().is_empty() {
        usage();
    }
    let workspace = std::fs::canonicalize(&workspace).with_context(|| format!("pasta {}", workspace.display()))?;
    let workspace = PathBuf::from(workspace.to_string_lossy().trim_start_matches(r"\\?\").to_string());
    let config = AppConfig::load()?;
    let lead = lead
        .or_else(|| config.default_lead.clone())
        .or_else(|| config.members.first().map(|m| m.id.clone()))
        .context("nenhum membro configurado; abra o app e monte a equipe")?;
    if config.member(&lead).is_none() {
        bail!("o membro `{lead}` não existe (veja `pantheon-cli members`)");
    }
    let members = members.unwrap_or_else(|| config.members.iter().map(|m| m.id.clone()).collect());
    let title = truncate_end(&message, 48);
    let mut session = Session::new(title, workspace, lead, members);
    session.max_rounds = rounds;
    if restricted {
        session.autonomy = Autonomy::Workspace;
    }
    let id = session.post(Author::User, FeedKind::Chat, message);
    session.unread_by_lead.push(id);
    session.run_state = RunState::Planning;
    let session = Arc::new(Mutex::new(session));

    let team = Team::new(session.clone(), config.clone(), Arc::new(DefaultBackend), Arc::new(|| {}), true);
    {
        let team = team.clone();
        tokio::spawn(async move {
            if tokio::signal::ctrl_c().await.is_ok() {
                eprintln!("\n[interrompendo…]");
                team.cancel();
            }
        });
    }
    let run = tokio::spawn(team.clone().handle_turn());
    let mut printed = 0usize;
    loop {
        let done = run.is_finished();
        {
            let guard = lock(&session);
            for item in &guard.feed[printed..] {
                let who = match &item.author {
                    Author::User => "Você".to_string(),
                    Author::System => "Pantheon".to_string(),
                    Author::Member(id) => config.member_name(id),
                };
                let tag = format!("{:?}", item.kind).to_uppercase();
                if item.kind == FeedKind::Tool {
                    println!("    · {who}: {}", item.text);
                } else {
                    println!("\n[{tag}] {who}:\n{}", item.text);
                }
            }
            printed = guard.feed.len();
        }
        if done {
            break;
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    let guard = lock(&session);
    store::save_session(&guard).context("salvando a sessão")?;
    println!("\n— sessão salva: {} ({} tarefas)", guard.id, guard.tasks.len());
    for task in &guard.tasks {
        println!("  {} [{}] {} → {}", task.id, task.status.label(), task.title, task.assignee);
    }
    Ok(())
}

fn lock(session: &Mutex<Session>) -> MutexGuard<'_, Session> {
    session.lock().unwrap_or_else(PoisonError::into_inner)
}
