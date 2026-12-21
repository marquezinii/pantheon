"""Built-in policy functions shipped with Pantheon.

Each submodule exports a ``POLICY_REGISTRY`` list — a catalog of
policy callables with their handler paths, descriptions, and
parameter schemas. The server discovers these at startup and
exposes them via ``GET /v1/policy-registry`` so users can browse
available policies and attach them to sessions.

The ``POLICY_REGISTRY`` convention::

    POLICY_REGISTRY = [
        {
            "handler": "pantheon.policies.builtins.safety.max_tool_calls_per_session",
            "kind": "factory",  # called with factory_params to produce evaluator
            "description": "Limits tool calls per session",
            "params_schema": {
                "type": "object",
                "properties": {
                    "limit": {
                        "type": "integer",
                        "description": "Max calls allowed per turn",
                        "default": 10,
                    }
                },
                "required": ["limit"],
            },
        },
    ]

Modules to scan are listed in :data:`BUILTIN_POLICY_MODULES`.
"""

from __future__ import annotations

# Modules scanned at startup for POLICY_REGISTRY entries.
# Add new builtin modules here.
BUILTIN_POLICY_MODULES = [
    "pantheon.policies.builtins.safety",
    "pantheon.policies.builtins.cost",
    "pantheon.policies.builtins.google",
    "pantheon.policies.builtins.tool_allowlist",
    "pantheon.policies.builtins.slack",
    "pantheon.policies.builtins.containment",
    "pantheon.policies.builtins.github",
    "pantheon.policies.builtins.gitlab",
    "pantheon.policies.builtins.working_dir",
    "pantheon.policies.builtins.risk_score",
    "pantheon.policies.builtins.routing",
    "pantheon.policies.builtins.cel",
    "pantheon.policies.builtins.prompt",
    "pantheon.policies.builtins.context",
    "pantheon.policies.builtins.orchestration",
    # Legacy alias module — registers old pantheon.inner.nessie.policies.*
    # handler paths so deployed bundles that pre-date the rename still work.
    "pantheon.inner.nessie.policies",
]
