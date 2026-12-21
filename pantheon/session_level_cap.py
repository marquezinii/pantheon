"""Server-owned cap metadata and its client-write reservation."""

from collections.abc import Iterable

from pantheon.errors import ErrorCode, PantheonError

# The server writes this immutable cap when creating a session.
TURN_LEVEL_CAP_LABEL = "pantheon.turn_level_cap"
FORWARDED_INPUT_CAP_LABEL = "pantheon.factory_forwarded_caps"
# Set while a native continuation moves the session, so its queue types no capped input.
FORWARDED_INPUTS_CLOSED_LABEL = "pantheon.factory_inputs_closed"


def reject_level_cap_labels(keys: Iterable[str]) -> None:
    """Refuse client or policy writes to cap metadata, regardless of feature flags."""
    present = set(keys)
    for key in (TURN_LEVEL_CAP_LABEL, FORWARDED_INPUT_CAP_LABEL, FORWARDED_INPUTS_CLOSED_LABEL):
        if key in present:
            raise PantheonError(
                f"label {key!r} is server-internal and cannot be set by clients",
                code=ErrorCode.INVALID_INPUT,
            )
