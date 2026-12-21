"""Per-user settings the server applies on the caller's behalf (``/v1/settings``)."""

from __future__ import annotations

import asyncio

from fastapi import APIRouter, Request

from pantheon.errors import ErrorCode, PantheonError
from pantheon.runner.identity import ORCHESTRATION_SOURCE_HEADER
from pantheon.server.auth import AuthProvider
from pantheon.server.mcp_identity import runner_authorized
from pantheon.server.permissions import session_memory_owner_id
from pantheon.server.routes._auth_helpers import require_user
from pantheon.server.routes.memory import _MemoryPreferenceRoute
from pantheon.server.schemas import (
    ManagedMemorySettings,
    SessionTitleInstructionsRequest,
    SessionTitleInstructionsResponse,
)
from pantheon.server.server_config import SESSION_TITLE_INSTRUCTIONS_MAX_CHARS
from pantheon.stores.conversation_store import ConversationStore
from pantheon.stores.permission_store import PermissionStore
from pantheon.stores.user_settings_store import UserSettingsStore


def create_user_settings_router(
    store: UserSettingsStore,
    auth_provider: AuthProvider | None = None,
    *,
    conversation_store: ConversationStore | None = None,
    permission_store: PermissionStore | None = None,
) -> APIRouter:
    """Build the caller-scoped settings router.

    :param store: Where the settings persist.
    :param auth_provider: Identifies the caller; ``None`` is single-user mode.
    :param conversation_store: Validates the runner binding for launch-time reads.
    :param permission_store: Resolves the session owner on multi-user servers.
    :returns: A configured :class:`APIRouter`.
    """
    router = APIRouter()
    memory_router = APIRouter(route_class=_MemoryPreferenceRoute)

    def read_memory_choice(request: Request) -> bool:
        source = (request.headers.get(ORCHESTRATION_SOURCE_HEADER) or "").strip()
        if source and permission_store is not None:
            # A bound runner may have no user credential, or one for a different user.
            if conversation_store is None:
                raise PantheonError("Session lookup unavailable", code=ErrorCode.FORBIDDEN)
            session = conversation_store.get_conversation(source)
            if session is None or not runner_authorized(request, session, bound_only=True):
                raise PantheonError("Session runner required", code=ErrorCode.FORBIDDEN)
            owner = session_memory_owner_id(conversation_store, session)
            if not owner.complete or owner.user_id is None:
                raise PantheonError("Session owner unavailable", code=ErrorCode.FORBIDDEN)
            user_id = owner.user_id
        else:
            user_id = require_user(request, auth_provider)
        if source:
            return store.get_managed_memory_enabled(user_id=user_id, strict=True)
        return store.get_managed_memory_enabled(user_id=user_id)

    @memory_router.get("/settings/managed-memory", response_model=ManagedMemorySettings)
    async def get_managed_memory(request: Request) -> ManagedMemorySettings:
        enabled = await asyncio.to_thread(read_memory_choice, request)
        return ManagedMemorySettings(enabled=enabled)

    @memory_router.put("/settings/managed-memory", response_model=ManagedMemorySettings)
    async def save_managed_memory(
        request: Request, body: ManagedMemorySettings
    ) -> ManagedMemorySettings:
        user_id = require_user(request, auth_provider)
        enabled = await asyncio.to_thread(
            store.save_managed_memory_enabled, body.enabled, user_id=user_id
        )
        return ManagedMemorySettings(enabled=enabled)

    router.include_router(memory_router)

    @router.get(
        "/settings/session-title-instructions",
        response_model=SessionTitleInstructionsResponse,
    )
    async def get_session_title_instructions(
        request: Request,
    ) -> SessionTitleInstructionsResponse:
        """Read the caller's own title instructions."""
        user_id = require_user(request, auth_provider)
        instructions = await asyncio.to_thread(
            store.get_session_title_instructions, user_id=user_id
        )
        return SessionTitleInstructionsResponse(
            instructions=instructions, max_chars=SESSION_TITLE_INSTRUCTIONS_MAX_CHARS
        )

    @router.put(
        "/settings/session-title-instructions",
        response_model=SessionTitleInstructionsResponse,
    )
    async def save_session_title_instructions(
        request: Request, body: SessionTitleInstructionsRequest
    ) -> SessionTitleInstructionsResponse:
        """Save or clear the caller's title instructions."""
        user_id = require_user(request, auth_provider)
        try:
            instructions = await asyncio.to_thread(
                store.save_session_title_instructions, body.instructions, user_id=user_id
            )
        except ValueError as exc:
            raise PantheonError(str(exc), code=ErrorCode.INVALID_INPUT) from exc
        return SessionTitleInstructionsResponse(
            instructions=instructions, max_chars=SESSION_TITLE_INSTRUCTIONS_MAX_CHARS
        )

    return router
