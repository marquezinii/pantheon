//! `omnidev pantheon …` — run an arbitrary pantheon command against this
//! checkout's pod via `uv run --python <pinned> pantheon …`.
//!
//! Unlike the supervised `process::ProcSpec`s, this runs in the foreground
//! (inheriting the user's stdio) and does *not* inject the log-mirror env
//! (`PANTHEON_LOG_TTY_FD` / `PANTHEON_LOG_FORCE_COLOR`): the user has a real
//! TTY, so pantheon's own terminal detection should win. The pod's isolation
//! env (`PANTHEON_DATA_DIR`, `PANTHEON_DATABASE_URI`, `PANTHEON_CONFIG_HOME`,
//! `PANTHEON_URL`) is applied on top of the inherited parent env, so a command
//! talks to the same pod the supervisor runs.

use std::path::PathBuf;

use crate::install::PYTHON_VERSION;
use crate::pod::Pod;

/// A resolved `uv run --python <pinned> pantheon …` invocation for the passthrough subcommand.
pub struct PantheonCmd {
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub cwd: PathBuf,
}

/// Build the command line + env for `uv run --python <pinned> pantheon <passthrough…>` rooted at
/// the pod's repo, with the pod's `PANTHEON_*` overrides applied.
pub fn build(pod: &Pod, passthrough: &[String]) -> PantheonCmd {
    let mut args = vec![
        "run".to_string(),
        "--python".to_string(),
        PYTHON_VERSION.to_string(),
        "pantheon".to_string(),
    ];
    args.extend_from_slice(passthrough);
    PantheonCmd {
        program: "uv".into(),
        args,
        env: pod.env(),
        cwd: pod.repo_root.clone(),
    }
}

/// Spawn the command in the foreground, inheriting stdio, and exit with its
/// status code. A spawn failure returns an error instead of exiting.
pub fn run(cmd: PantheonCmd) -> anyhow::Result<()> {
    let mut command = std::process::Command::new(&cmd.program);
    command.args(&cmd.args).current_dir(&cmd.cwd);
    for (k, v) in &cmd.env {
        command.env(k, v);
    }
    let status = command.status()?;
    std::process::exit(status.code().unwrap_or(1));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::Ports;

    fn tempdir() -> PathBuf {
        let unique = format!(
            "omnidev-pantheon-cmd-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let dir = std::env::temp_dir().join(unique);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn make_pod() -> Pod {
        let _guard = crate::paths::lock_test_env();
        Pod::create(
            tempdir(),
            tempdir(),
            Ports {
                server: 19191,
                vite: 19292,
            },
            "127.0.0.1".into(),
            Vec::new(),
        )
        .unwrap()
    }

    #[test]
    fn forwards_passthrough_args_after_uv_run_pantheon() {
        let pod = make_pod();
        let cmd = build(&pod, &["agent".into(), "run".into(), "fix tests".into()]);
        assert_eq!(cmd.program, "uv");
        assert_eq!(
            cmd.args.iter().map(String::as_str).collect::<Vec<_>>(),
            vec![
                "run",
                "--python",
                PYTHON_VERSION,
                "pantheon",
                "agent",
                "run",
                "fix tests"
            ]
        );
        assert_eq!(cmd.cwd, pod.repo_root);
    }

    #[test]
    fn empty_passthrough_is_just_uv_run_pantheon() {
        let pod = make_pod();
        let cmd = build(&pod, &[]);
        assert_eq!(
            cmd.args.iter().map(String::as_str).collect::<Vec<_>>(),
            vec!["run", "--python", PYTHON_VERSION, "pantheon"]
        );
    }

    #[test]
    fn applies_pod_isolation_env() {
        let pod = make_pod();
        let cmd = build(&pod, &["config".into(), "show".into()]);

        let data_dir = cmd
            .env
            .iter()
            .find(|(k, _)| k == "PANTHEON_DATA_DIR")
            .map(|(_, v)| v.clone());
        assert_eq!(
            data_dir,
            Some(pod.dir.join("data/pantheon").display().to_string())
        );

        let url = cmd
            .env
            .iter()
            .find(|(k, _)| k == "PANTHEON_URL")
            .map(|(_, v)| v.clone());
        assert_eq!(url, Some(pod.server_url()));

        let db = cmd
            .env
            .iter()
            .find(|(k, _)| k == "PANTHEON_DATABASE_URI")
            .map(|(_, v)| v.clone());
        assert_eq!(db, Some(pod.db_uri()));

        let config_home = cmd
            .env
            .iter()
            .find(|(k, _)| k == "PANTHEON_CONFIG_HOME")
            .map(|(_, v)| v.clone());
        assert_eq!(config_home, Some(pod.config_dir().display().to_string()));

        assert!(cmd.env.iter().all(|(k, _)| k != "HOME"));
        assert!(cmd.env.iter().all(|(k, _)| !k.starts_with("XDG_")));
    }

    #[test]
    fn omits_log_mirror_env() {
        let pod = make_pod();
        let cmd = build(&pod, &["host".into()]);
        assert!(cmd
            .env
            .iter()
            .find(|(k, _)| k == "PANTHEON_LOG_TTY_FD")
            .is_none());
        assert!(cmd
            .env
            .iter()
            .find(|(k, _)| k == "PANTHEON_LOG_FORCE_COLOR")
            .is_none());
    }
}
