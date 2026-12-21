"""Pantheon: A declarative agent authoring and runtime framework."""

# Some libraries we transitively depend on call ``hashlib.md5()``
# without ``usedforsecurity=False`` for non-security content hashes.
# On FIPS-enabled OpenSSL builds the bare md5 constructor raises
# ``ValueError: digital envelope routines: EVP_DigestInit_ex disabled
# for FIPS``, which crashes the entire framework boot. Patch md5 here,
# at the package import boundary, so every consumer — including
# subprocesses spawned via ``-m pantheon`` in e2e tests — picks up
# the fix before any dependency import touches it. The flag is the
# standard Python 3.9+ opt-out for non-security md5 calls and is a
# harmless no-op on non-FIPS hosts.
import hashlib as _fips_safe_hashlib

_fips_safe_orig_md5 = _fips_safe_hashlib.md5


def _fips_safe_md5(*args, **kwargs):  # type: ignore[no-untyped-def]
    kwargs.setdefault("usedforsecurity", False)
    return _fips_safe_orig_md5(*args, **kwargs)


_fips_safe_hashlib.md5 = _fips_safe_md5

# Mirror legacy ``OMNIAGENTS_*`` env vars onto their new ``PANTHEON_*`` names
# before any submodule below reads the environment, so the dual-read
# backward-compat fallback is in effect for the entire package.
from pantheon._env_compat import mirror_legacy_env as _mirror_legacy_env  # noqa: E402

_mirror_legacy_env()

# The public names below re-export lazily (PEP 562). This package init is on
# the hot path of every ``python -m pantheon.<hook>`` subprocess Claude Code
# spawns — once per streamed text chunk (the TUI blocks on the MessageDisplay
# hook), per statusline refresh, and per tool call — and eagerly importing the
# datamodel/executor graph here cost those spawns ~250 ms each. Names resolve
# on first attribute access and are cached in module globals; the import-graph
# guards live in tests/harnesses/claude_native/test_claude_native_message_display_hook.py and the
# wall-clock trend in the ``native_hook_spawn`` benchmark journey.
import importlib  # noqa: E402
from typing import TYPE_CHECKING, Any  # noqa: E402

if TYPE_CHECKING:
    from pantheon.inner.claude_sdk_executor import ClaudeSDKExecutor as ClaudeSDKExecutor
    from pantheon.inner.codex_executor import CodexExecutor as CodexExecutor
    from pantheon.inner.databricks_executor import DatabricksExecutor as DatabricksExecutor
    from pantheon.inner.datamodel import (
        AgentDef as AgentDef,
    )
    from pantheon.inner.datamodel import (
        Connection as Connection,
    )
    from pantheon.inner.datamodel import (
        Credentials as Credentials,
    )
    from pantheon.inner.datamodel import (
        History as History,
    )
    from pantheon.inner.datamodel import (
        Memory as Memory,
    )
    from pantheon.inner.datamodel import (
        MemoryConfig as MemoryConfig,
    )
    from pantheon.inner.datamodel import (
        Message as Message,
    )
    from pantheon.inner.datamodel import (
        ParamDef as ParamDef,
    )
    from pantheon.inner.datamodel import (
        SessionState as SessionState,
    )
    from pantheon.inner.executor import (
        Executor as Executor,
    )
    from pantheon.inner.executor import (
        ExecutorConfig as ExecutorConfig,
    )
    from pantheon.inner.executor import (
        ExecutorError as ExecutorError,
    )
    from pantheon.inner.executor import (
        ExecutorEvent as ExecutorEvent,
    )
    from pantheon.inner.executor import (
        TextChunk as TextChunk,
    )
    from pantheon.inner.executor import (
        ToolCallComplete as ToolCallComplete,
    )
    from pantheon.inner.executor import (
        ToolCallRequest as ToolCallRequest,
    )
    from pantheon.inner.executor import (
        TurnCancelled as TurnCancelled,
    )
    from pantheon.inner.executor import (
        TurnComplete as TurnComplete,
    )
    from pantheon.inner.loader import load_agent_def as load_agent_def
    from pantheon.inner.open_responses_sdk import OpenResponsesExecutor as OpenResponsesExecutor
    from pantheon.inner.openai_agents_sdk_executor import (
        OpenAIAgentsSDKExecutor as OpenAIAgentsSDKExecutor,
    )
    from pantheon.inner.policies import (
        FunctionPolicy as FunctionPolicy,
    )
    from pantheon.inner.policies import (
        Policy as Policy,
    )
    from pantheon.inner.policies import (
        PolicyAction as PolicyAction,
    )
    from pantheon.inner.policies import (
        PolicyResult as PolicyResult,
    )
    from pantheon.inner.policies import (
        PromptPolicy as PromptPolicy,
    )
    from pantheon.inner.tools import (
        AgentTool as AgentTool,
    )
    from pantheon.inner.tools import (
        CancellableFunctionTool as CancellableFunctionTool,
    )
    from pantheon.inner.tools import (
        FunctionTool as FunctionTool,
    )
    from pantheon.inner.tools import (
        HandoffTool as HandoffTool,
    )
    from pantheon.inner.tools import (
        InheritedTool as InheritedTool,
    )
    from pantheon.inner.tools import (
        MCPTool as MCPTool,
    )
    from pantheon.inner.tools import (
        SkillTool as SkillTool,
    )
    from pantheon.inner.tools import (
        Tool as Tool,
    )
    from pantheon.inner.tracing import (
        disable_tracing as disable_tracing,
    )
    from pantheon.inner.tracing import (
        enable_tracing as enable_tracing,
    )
    from pantheon.inner.tracing import (
        is_tracing_enabled as is_tracing_enabled,
    )

# Public name → defining module for the always-present re-exports.
_LAZY_EXPORTS = {
    "AgentDef": "pantheon.inner.datamodel",
    "Connection": "pantheon.inner.datamodel",
    "Credentials": "pantheon.inner.datamodel",
    "History": "pantheon.inner.datamodel",
    "Memory": "pantheon.inner.datamodel",
    "MemoryConfig": "pantheon.inner.datamodel",
    "Message": "pantheon.inner.datamodel",
    "ParamDef": "pantheon.inner.datamodel",
    "SessionState": "pantheon.inner.datamodel",
    "Executor": "pantheon.inner.executor",
    "ExecutorConfig": "pantheon.inner.executor",
    "ExecutorError": "pantheon.inner.executor",
    "ExecutorEvent": "pantheon.inner.executor",
    "TextChunk": "pantheon.inner.executor",
    "ToolCallComplete": "pantheon.inner.executor",
    "ToolCallRequest": "pantheon.inner.executor",
    "TurnCancelled": "pantheon.inner.executor",
    "TurnComplete": "pantheon.inner.executor",
    "FunctionPolicy": "pantheon.inner.policies",
    "Policy": "pantheon.inner.policies",
    "PolicyAction": "pantheon.inner.policies",
    "PolicyResult": "pantheon.inner.policies",
    "PromptPolicy": "pantheon.inner.policies",
    "AgentTool": "pantheon.inner.tools",
    "CancellableFunctionTool": "pantheon.inner.tools",
    "FunctionTool": "pantheon.inner.tools",
    "HandoffTool": "pantheon.inner.tools",
    "InheritedTool": "pantheon.inner.tools",
    "MCPTool": "pantheon.inner.tools",
    "SkillTool": "pantheon.inner.tools",
    "Tool": "pantheon.inner.tools",
    "load_agent_def": "pantheon.inner.loader",
    "disable_tracing": "pantheon.inner.tracing",
    "enable_tracing": "pantheon.inner.tracing",
    "is_tracing_enabled": "pantheon.inner.tracing",
}

# Optional executors resolve to ``None`` when their extra's dependencies are
# absent, matching the former eager try/except imports. Databricks also
# tolerates ``OSError``: its SDK can raise one probing credentials at import.
_OPTIONAL_EXPORTS = {
    "DatabricksExecutor": ("pantheon.inner.databricks_executor", (OSError, ImportError)),
    "ClaudeSDKExecutor": ("pantheon.inner.claude_sdk_executor", (ImportError,)),
    "OpenResponsesExecutor": ("pantheon.inner.open_responses_sdk", (ImportError,)),
    "OpenAIAgentsSDKExecutor": ("pantheon.inner.openai_agents_sdk_executor", (ImportError,)),
    "CodexExecutor": ("pantheon.inner.codex_executor", (ImportError,)),
}


def __getattr__(name: str) -> Any:
    """Resolve a lazy re-export (or submodule) on first attribute access."""
    target = _LAZY_EXPORTS.get(name)
    if target is not None:
        value = getattr(importlib.import_module(target), name)
        globals()[name] = value
        return value
    optional = _OPTIONAL_EXPORTS.get(name)
    if optional is not None:
        target, absent_exceptions = optional
        try:
            value = getattr(importlib.import_module(target), name)
        except absent_exceptions:
            value = None
        globals()[name] = value
        return value
    # The eager imports used to bind ``inner`` (and other submodules touched
    # by them) as package attributes; keep ``pantheon.<submodule>`` access
    # working for consumers that only ran ``import pantheon``.
    try:
        return importlib.import_module(f"{__name__}.{name}")
    except ModuleNotFoundError as exc:
        if exc.name != f"{__name__}.{name}":
            raise
        raise AttributeError(f"module {__name__!r} has no attribute {name!r}") from None


def __dir__() -> list[str]:
    """Include the lazy re-exports in ``dir(pantheon)``."""
    return sorted(set(globals()) | set(__all__))


__all__ = [
    "AgentDef",
    "AgentTool",
    "CancellableFunctionTool",
    "ClaudeSDKExecutor",
    "CodexExecutor",
    "Connection",
    "Credentials",
    "DatabricksExecutor",
    "Executor",
    "ExecutorConfig",
    "ExecutorError",
    "ExecutorEvent",
    "FunctionPolicy",
    "FunctionTool",
    "HandoffTool",
    "History",
    "InheritedTool",
    "MCPTool",
    "Memory",
    "MemoryConfig",
    "Message",
    "OpenAIAgentsSDKExecutor",
    "OpenResponsesExecutor",
    "ParamDef",
    "Policy",
    "PolicyAction",
    "PolicyResult",
    "PromptPolicy",
    "SessionState",
    "SkillTool",
    "TextChunk",
    "Tool",
    "ToolCallComplete",
    "ToolCallRequest",
    "TurnCancelled",
    "TurnComplete",
    "disable_tracing",
    "enable_tracing",
    "is_tracing_enabled",
    "load_agent_def",
]
