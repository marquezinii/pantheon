# Changelog

All notable changes to the Pantheon VS Code extension are documented here.

## [0.1.0]

Initial release — a minimal, iframe-only client for a locally running Pantheon
server.

- Open a running local Pantheon server in an editor-beside panel.
- **Pantheon: Open** command, available from the editor-title bar and the
command palette, plus an activity-bar view with an "Open Pantheon" button.
- Automatically discovers a local server via `~/.pantheon/local_server.pid`, or
point the extension at one with the `pantheon.serverUrl` setting. Localhost
servers only in this build.

