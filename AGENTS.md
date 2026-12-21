# Agent guidance

Guidance for AI agents (Claude Code, Codex, Copilot, etc.) working in this repository.

## What this is

Pantheon is a native desktop app in Rust (egui) where several AI models work as an
engineering team under a lead. It is a Cargo workspace with two crates:

- `crates/engine` (`pantheon-engine`): everything that is not UI. Providers and members
  (`config`), API keys in the OS credential store (`secrets`), HTTP chat clients (`llm`),
  Claude Code and Codex through their CLIs (`cli_agents`), the tools API members use
  (`tools`), running one member (`agent`), the team orchestrator (`team`) and its prompts
  (`prompts`), and session persistence (`store`).
- `crates/desktop` (`pantheon`): the egui app (`pantheon` binary) and the headless
  `pantheon-cli`, both on top of the engine.

Keep UI out of the engine and engine logic out of the desktop crate.

## Conventions

- Code, identifiers, comments and commit messages in English; user-facing text (UI strings,
  prompts shown to the user, README) in Brazilian Portuguese.
- Search for and reuse existing helpers (`util`, `json_extract`) before adding code.
- Shared dependency versions live in `[workspace.dependencies]` in the root `Cargo.toml`;
  crates refer to them with `.workspace = true`.
- Errors: `anyhow::Result` with `.context(...)` at I/O boundaries; no `unwrap()` outside tests
  and truly infallible cases.
- API keys never go to `config.json` or logs: use `secrets`.
- Commits follow Conventional Commits (`feat(engine): ...`, `fix(desktop): ...`).

## Checks

Run before committing; CI runs the same on Windows:

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Add a unit test for non-trivial behavior. Tests must not need network access, API keys or the
real `claude`/`codex` CLIs: use the mock backends the existing tests use (see
`team::tests::full_request_plans_debates_executes_and_reviews`).
