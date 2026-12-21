"""How to spell an ``pantheon`` command back to the user.

When a deployment wraps the CLI (e.g. ``isaac omni``) it sets
``PANTHEON_WRAPPER_COMMAND`` and refuses naked ``pantheon`` calls (see the
wrapper guard in :mod:`pantheon.cli`). Followup hints that tell the user to run
a command must then name the wrapper (``isaac omni stop``) rather than the
naked binary (``pantheon stop``), or they suggest exactly the command the guard
rejects. :func:`cli_invocation` centralizes that spelling: hints interpolate it
in place of the leading ``pantheon``/``omni`` token so every one honors the
configured wrapper.
"""

from __future__ import annotations

import os
from collections.abc import Mapping

DEFAULT_CLI_NAME = "pantheon"
WRAPPER_COMMAND_ENV = "PANTHEON_WRAPPER_COMMAND"


def cli_invocation(*, name: str = DEFAULT_CLI_NAME, env: Mapping[str, str] | None = None) -> str:
    """Return the token that invokes the CLI: the configured wrapper, else ``name``.

    ``name`` is the naked binary the hint would otherwise use (``pantheon`` or
    its ``omni`` alias); it is kept verbatim when no wrapper is configured, so a
    hint reads ``pantheon stop`` normally and ``isaac omni stop`` when
    ``PANTHEON_WRAPPER_COMMAND=isaac omni``.
    """
    if env is None:
        env = os.environ
    return (env.get(WRAPPER_COMMAND_ENV) or "").strip() or name
