"""Module registry for the brain.

A module is a self-contained vertical slice. It declares its metadata via a
``ModuleManifest`` (see ``modules/<name>/manifest.py``). The brain discovers
and validates these manifests, then wires their routers into the app.
"""

from __future__ import annotations

from dataclasses import dataclass, field


@dataclass(frozen=True)
class ModuleManifest:
    name: str
    prefix: str
    tags: tuple[str, ...] = ()
    router_path: str = ""  # "package.module:attribute"
    models_path: str = ""  # dotted path to models module (optional)
    permissions: tuple[str, ...] = ()
    depends_on: tuple[str, ...] = field(default_factory=tuple)
    enabled: bool = True  # False = registered but not mounted (not yet promoted)


# Registered module manifests. Add new modules here (or via discovery later).
MODULES: list[ModuleManifest] = []


def register_manifest(manifest: ModuleManifest) -> None:
    if any(m.name == manifest.name for m in MODULES):
        # Idempotent: manifest already registered (e.g., during test re-discovery).
        return
    MODULES.append(manifest)


def get_manifest(name: str) -> ModuleManifest | None:
    return next((m for m in MODULES if m.name == name), None)


def load_router(manifest: ModuleManifest):
    """Import and return the router object declared by a manifest."""
    if not manifest.router_path:
        return None
    module_path, attr = manifest.router_path.split(":")
    import importlib

    mod = importlib.import_module(module_path)
    return getattr(mod, attr)


def validate_dependencies(known: set[str]) -> list[str]:
    """Return a list of missing-dependency errors."""
    errors: list[str] = []
    for m in MODULES:
        for dep in m.depends_on:
            if dep not in known:
                errors.append(f"module '{m.name}' depends on unknown module '{dep}'")
    return errors
