"""Client-declared launch context for joining server audit requests."""

from __future__ import annotations

import uuid
from collections.abc import Mapping

import click

from pantheon.cli_auth import PANTHEON_SLICE_KEY_HEADER

_LAUNCH_HEADERS = {
    "X-Pantheon-Launch-Id": "client_launch_id",
    "X-Pantheon-Launch-Mode": "client_launch_mode",
    "X-Pantheon-Launch-Command": "client_launch_command",
    "X-Pantheon-Caller-Host-Id": "client_host_id",
}


def launch_audit_headers(*, host_id: str, fresh: bool) -> dict[str, str]:
    """Identify one launch attempt without capturing CLI arguments or prompts."""
    context = click.get_current_context(silent=True)
    command = (context.command.name if context else None) or "unknown"
    if len(command) > 256 or not command.isascii() or not command.isprintable():
        command = "unknown"
    return {
        "X-Pantheon-Launch-Id": uuid.uuid4().hex,
        "X-Pantheon-Launch-Mode": "fresh" if fresh else "ensure_existing",
        "X-Pantheon-Launch-Command": command,
        "X-Pantheon-Caller-Host-Id": host_id,
    }


def request_client_audit_attributes(headers: Mapping[str, str]) -> dict[str, str]:
    """Read bounded diagnostic hints; they are never authentication or routing inputs."""
    normalized = {key.lower(): value for key, value in headers.items()}
    fields = {
        **_LAUNCH_HEADERS,
        "User-Agent": "client_user_agent",
        PANTHEON_SLICE_KEY_HEADER: "request_slice_key",
    }
    return {
        attribute: value
        for header, attribute in fields.items()
        if (value := normalized.get(header.lower()))
        and len(value) <= 256
        and value.isascii()
        and value.isprintable()
    }
