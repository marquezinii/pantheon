"""Single source of truth for Pantheon wrapper-session labels.

Wrapper-style sessions (``pantheon claude`` today; future
``codex`` / ``pi`` wrappers tomorrow) stamp an ``pantheon.wrapper``
label on the conversation row at creation time. The server reads it
to gate behavior (claude-native message bypass at
``pantheon/server/routes/sessions.py:182-183``); the chat redirect
and resume dispatcher read it to route a resume to the right
runtime.

The values are tiny string constants that need to match across at
least four call sites. Centralizing them here lets us:

* keep ``pantheon.repl._resume_picker`` decoupled from the
  ``pantheon.harnesses.claude_native.main`` import graph (which pulls in tmux /
  websocket code); the picker just imports this module instead;
* fail fast in CI if a refactor diverges any of the call sites
  (see ``tests/test_wrapper_labels.py``);
* expose one symbol per concept so a future ``codex`` wrapper adds
  another constant here rather than another stringly-typed literal.
"""

from __future__ import annotations

# Label key stamped on every wrapper-owned conversation. Reserved
# for the ``pantheon.*`` namespace; never reused for guardrails /
# policy labels.
WRAPPER_LABEL_KEY = "pantheon.wrapper"

# Identifies parent-owned children reported over ACP.
ACP_SUBAGENT_ID_LABEL_KEY = "pantheon.acp.subagent_id"

# Label key + value that put the Web UI in terminal-first mode (the inline
# native-CLI terminal renders as the main view; the Web UI gates on
# ``labels["pantheon.ui"] == "terminal"``). Stamped at creation for the
# native-CLI wrapper agents alongside WRAPPER_LABEL_KEY. Centralized here so
# the fork route can re-derive it for a switched agent rather than copying
# the source's (which would put an SDK clone wrongly in terminal mode).
UI_MODE_LABEL_KEY = "pantheon.ui"
UI_MODE_TERMINAL_VALUE = "terminal"

# Value the ``pantheon claude`` wrapper writes into
# ``conversations.labels[WRAPPER_LABEL_KEY]``. Treated as a string
# literal on the wire (see API.md "Bind Session Runner") so changes
# here are a server-side contract break.
CLAUDE_NATIVE_WRAPPER_VALUE = "claude-code-native-ui"

# Value the ``pantheon codex`` wrapper writes into
# ``conversations.labels[WRAPPER_LABEL_KEY]``.
CODEX_NATIVE_WRAPPER_VALUE = "codex-native-ui"

# Value the ``pantheon pi`` wrapper writes into
# ``conversations.labels[WRAPPER_LABEL_KEY]``.
PI_NATIVE_WRAPPER_VALUE = "pi-native-ui"

# Value the ``pantheon opencode`` wrapper writes into
# ``conversations.labels[WRAPPER_LABEL_KEY]``.
OPENCODE_NATIVE_WRAPPER_VALUE = "opencode-native-ui"

# Value the ``pantheon cursor`` wrapper writes into
# ``conversations.labels[WRAPPER_LABEL_KEY]``.
CURSOR_NATIVE_WRAPPER_VALUE = "cursor-native-ui"

# Value the ``pantheon kiro`` wrapper writes into
# ``conversations.labels[WRAPPER_LABEL_KEY]``.
KIRO_NATIVE_WRAPPER_VALUE = "kiro-native-ui"

# Value the ``pantheon goose`` wrapper writes into
# ``conversations.labels[WRAPPER_LABEL_KEY]``.
GOOSE_NATIVE_WRAPPER_VALUE = "goose-native-ui"

# Value the ``pantheon antigravity`` native (agy TUI) wrapper writes into
# ``conversations.labels[WRAPPER_LABEL_KEY]``.
ANTIGRAVITY_NATIVE_WRAPPER_VALUE = "antigravity-native-ui"

# Value stamped on mirrored Antigravity child sessions.
ANTIGRAVITY_NATIVE_SUBAGENT_WRAPPER_VALUE = "antigravity-native-ui-subagent"

# Value the ``pantheon qwen`` wrapper writes into
# ``conversations.labels[WRAPPER_LABEL_KEY]``.
QWEN_NATIVE_WRAPPER_VALUE = "qwen-native-ui"

# Value the ``pantheon kimi`` wrapper writes into
# ``conversations.labels[WRAPPER_LABEL_KEY]``.
KIMI_NATIVE_WRAPPER_VALUE = "kimi-native-ui"

# Value the ``pantheon devin`` wrapper writes into
# ``conversations.labels[WRAPPER_LABEL_KEY]``.
DEVIN_NATIVE_WRAPPER_VALUE = "devin-native-ui"
# Value the ``pantheon hermes`` wrapper writes into
# ``conversations.labels[WRAPPER_LABEL_KEY]``.
HERMES_NATIVE_WRAPPER_VALUE = "hermes-native-ui"
