"""Keep cross-plane writes behind pantheon.planes, while retiring existing imports."""

from __future__ import annotations

import ast
from importlib.util import resolve_name
from pathlib import Path

RULE_NAME = "plane-import-contract"
HINT = (
    "Use pantheon.planes for cross-plane operations. Remove stale exemptions; do not add new ones."
)

# Each exception names its owning area and why the existing crossing remains.
ALLOWLIST: dict[tuple[str, str], str] = {
    (
        "pantheon.factory.file_routes",
        "pantheon.server.routes._sessions.helpers",
    ): "Factory file uploads still share session file validation and upload limits.",
    (
        "pantheon.factory.file_routes",
        "pantheon.server.routes.sessions.routes_resources",
    ): "Factory image uploads still use the session image-compression gate.",
    (
        "pantheon.server.app",
        "pantheon.factory.share_provider",
    ): "Server construction still wires the SQL project share provider for both planes.",
    (
        "pantheon.server.routes.projects",
        "pantheon.server.routes.sessions",
    ): "Project edits still publish changes through the session event broadcaster.",
    (
        "pantheon.stores.project_store.sqlalchemy_store",
        "pantheon.factory.identity_store",
    ): "Project storage still removes role identities when deleting a project.",
    (
        "pantheon.stores.project_store.sqlalchemy_store",
        "pantheon.factory.seen",
    ): "Project storage still removes per-user seen markers when deleting a project.",
    (
        "pantheon.stores.project_store.sqlalchemy_store",
        "pantheon.factory.share_provider",
    ): "Project storage still removes grants when deleting a project.",
    (
        "pantheon.stores.project_store.sqlalchemy_store",
        "pantheon.factory.ticket_store",
    ): "Project storage still checks and removes tickets when deleting a project.",
}


def _project(module: str) -> bool:
    return module == "pantheon.server.routes.projects" or _within(module, "pantheon.factory")


def _within(module: str, root: str) -> bool:
    return module == root or module.startswith(root + ".")


def _factory_store(module: str) -> bool:
    if not _within(module, "pantheon.factory"):
        return False
    return module.rsplit(".", 1)[-1] in {
        "store",
        "project_settings",
        "seen",
        "share_provider",
        "files",
        "file_folders",
    } or module.rsplit(".", 1)[-1].endswith("_store")


def _forbidden(source: str, target: str) -> bool:
    if _within(source, "pantheon.planes"):
        return False
    if _project(source):
        return any(
            _within(target, root)
            for root in (
                "pantheon.server.routes.sessions",
                "pantheon.server.routes._sessions",
                "pantheon.server.startup_inputs",
            )
        )
    return _factory_store(target)


def crossings(root: Path) -> dict[tuple[str, str], tuple[Path, int]]:
    """Resolve every static import, including function-local and type-only imports."""
    modules = {}
    for path in (root / "pantheon").rglob("*.py"):
        parts = path.relative_to(root).with_suffix("").parts
        module = ".".join(parts[:-1] if parts[-1] == "__init__" else parts)
        modules[module] = path
    found = {}
    for source, path in sorted(modules.items()):
        package = source if path.name == "__init__.py" else source.rpartition(".")[0]
        for node in ast.walk(ast.parse(path.read_text(), filename=str(path))):
            if isinstance(node, ast.Import):
                targets = [alias.name for alias in node.names]
            elif isinstance(node, ast.ImportFrom):
                base = node.module or ""
                if node.level:
                    base = resolve_name("." * node.level + base, package)
                targets = [base] + [f"{base}.{alias.name}" for alias in node.names]
            else:
                continue
            for target in targets:
                # An imported symbol belongs to its longest existing module prefix.
                while target and target not in modules:
                    target = target.rpartition(".")[0]
                if target and _forbidden(source, target):
                    found[(source, target)] = (path.relative_to(root), node.lineno)
    return found


def check() -> list[str]:
    """Reject new crossings and exemptions whose imports have been removed."""
    found = crossings(Path(__file__).resolve().parents[2])
    errors = [
        f"{path}:{line}: {RULE_NAME}: {source} must not import {target}; use pantheon.planes"
        for (source, target), (path, line) in found.items()
        if (source, target) not in ALLOWLIST
    ]
    errors.extend(
        f"{__file__}: {RULE_NAME}: remove stale exemption {source} -> {target}"
        for source, target in sorted(ALLOWLIST.keys() - found.keys())
    )
    errors.extend(
        f"{__file__}: {RULE_NAME}: exemption {source} -> {target} needs an owner and reason"
        for (source, target), reason in ALLOWLIST.items()
        if not reason.strip()
    )
    return errors
