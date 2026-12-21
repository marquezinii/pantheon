//! Sessions are saved as one JSON file each under `<home>/sessions`.

use std::path::PathBuf;

use anyhow::{Context, Result};

use crate::config::home_dir;
use crate::model::Session;

pub fn sessions_dir() -> PathBuf {
    home_dir().join("sessions")
}

fn session_path(id: &str) -> PathBuf {
    sessions_dir().join(format!("{id}.json"))
}

pub fn save_session(session: &Session) -> Result<()> {
    let dir = sessions_dir();
    std::fs::create_dir_all(&dir)?;
    let path = session_path(&session.id);
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(session)?)?;
    std::fs::rename(&tmp, &path).with_context(|| format!("salvando {}", path.display()))?;
    Ok(())
}

/// Every saved session, most recently updated first. Unreadable files are skipped.
pub fn load_sessions() -> Vec<Session> {
    let Ok(entries) = std::fs::read_dir(sessions_dir()) else {
        return Vec::new();
    };
    let mut sessions: Vec<Session> = entries
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .filter_map(|path| std::fs::read_to_string(path).ok())
        .filter_map(|text| serde_json::from_str::<Session>(&text).ok())
        .collect();
    for session in &mut sessions {
        // A session saved mid-run was interrupted; its running tasks did not finish.
        for task in &mut session.tasks {
            if task.status == crate::model::TaskStatus::Running {
                task.status = crate::model::TaskStatus::Pending;
            }
        }
    }
    sessions.sort_by_key(|s| std::cmp::Reverse(s.updated_at));
    sessions
}

/// Move the session file to the trash folder instead of deleting it outright.
pub fn archive_session(id: &str) -> Result<()> {
    let path = session_path(id);
    if !path.exists() {
        return Ok(());
    }
    let archive = home_dir().join("archived");
    std::fs::create_dir_all(&archive)?;
    std::fs::rename(&path, archive.join(format!("{id}.json")))?;
    Ok(())
}
