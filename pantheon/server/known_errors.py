"""The coded answer the server gives an exception that is not an ``PantheonError``.

The app's exception handlers answer with it, and so does any route that catches
broadly and must not report one of these as an internal error.
"""

from __future__ import annotations

from sqlalchemy.exc import StatementError

from pantheon.db.envelope import EnvelopeCipherUnavailableError, EnvelopeDecodeError
from pantheon.errors import (
    ErrorCode,
    PantheonError,
    is_cancelled_rpc_error,
    is_permission_denied_rpc_error,
)
from pantheon.stores.conversation_store import ConversationNotFoundError
from pantheon.util.uuid import InvalidUuidError


def known_exception_error(exc: BaseException, path: str) -> PantheonError | None:
    """The error the server answers *exc* with, or ``None`` when it is a generic 500.

    :param exc: The exception a request raised.
    :param path: The request's path, which a backing service's denial names.
    :returns: The coded error, e.g. ``not_found`` for an id no ``Uuid16`` column
        can hold, or ``None`` for an exception the server reports as
        ``internal_error``.
    """
    # A bind failure arrives wrapped by SQLAlchemy; any other StatementError is a
    # database failure.
    cause = exc.orig if isinstance(exc, StatementError) else exc
    if isinstance(exc, ConversationNotFoundError) or (
        cause is not exc and isinstance(cause, InvalidUuidError)
    ):
        return PantheonError("Not found.", code=ErrorCode.NOT_FOUND)
    if isinstance(cause, EnvelopeCipherUnavailableError):
        return PantheonError(
            "Stored content is temporarily unavailable.", code=ErrorCode.STORAGE_UNAVAILABLE
        )
    if isinstance(cause, EnvelopeDecodeError):
        return PantheonError(
            "Stored content could not be read.", code=ErrorCode.STORED_CONTENT_UNREADABLE
        )
    if is_cancelled_rpc_error(exc):
        return PantheonError(
            "The backing service cancelled the call; please retry.",
            code=ErrorCode.UPSTREAM_CANCELLED,
        )
    if is_permission_denied_rpc_error(exc):
        return PantheonError(
            f"Access to {path} was denied by a backing "
            "service. Verify you still have access to the underlying "
            "resource, or ask an administrator to grant it.",
            code=ErrorCode.UPSTREAM_PERMISSION_DENIED,
        )
    return None
