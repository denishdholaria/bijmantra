"""Wiring helpers: connect registered modules to a FastAPI app.

The brain owns wiring; modules own behavior.
"""

from __future__ import annotations

import importlib
import logging
import pathlib
import pkgutil

from fastapi import FastAPI

from brain.registry import MODULES, load_router, validate_dependencies


logger = logging.getLogger(__name__)


def _discover_manifests() -> None:
    """Import every module's manifest so it self-registers."""
    try:
        import app.modules as modules_pkg
    except Exception as exc:  # pragma: no cover
        logger.warning("Could not import app.modules: %s", exc)
        return
    for info in pkgutil.iter_modules(modules_pkg.__path__):
        manifest_file = pathlib.Path(modules_pkg.__file__).parent / info.name / "manifest.py"
        if not manifest_file.is_file():
            # No manifest file -> skip quietly (transitional).
            continue
        try:
            importlib.import_module(f"app.modules.{info.name}.manifest")
        except Exception as exc:
            # Manifest exists but failed to import -> fail clearly.
            raise RuntimeError(
                f"Manifest for module '{info.name}' exists at {manifest_file} "
                f"but failed to import: {exc}"
            ) from exc


def register_modules(app: FastAPI, base_prefix: str = "/api/v2") -> None:
    """Mount every registered module's router onto ``app`` under ``base_prefix``."""
    _discover_manifests()
    known = {m.name for m in MODULES}
    errors = validate_dependencies(known)
    if errors:
        raise RuntimeError("Module dependency validation failed:\n" + "\n".join(errors))

    # Detect duplicate method/path registrations across enabled modules.
    seen_routes: set[tuple[str, str]] = set()
    _PRIORITY = {"field": 0, "crop_calendar": 1}
    for manifest in sorted(MODULES, key=lambda m: (_PRIORITY.get(m.name, 2), m.name)):
        if not manifest.enabled:
            logger.info("Module '%s' registered but not mounted (enabled=False)", manifest.name)
            continue
        router = load_router(manifest)
        if router is None:
            raise RuntimeError(
                f"Enabled module '{manifest.name}' declares no resolvable router "
                f"(router_path={manifest.router_path!r})"
            )
        clean_prefix = manifest.prefix.strip("/")
        full_prefix = (
            f"{base_prefix.rstrip('/')}/{clean_prefix}" if clean_prefix else base_prefix.rstrip("/")
        )
        # Check for duplicate routes before mounting.
        for route in getattr(router, "routes", []):
            methods = getattr(route, "methods", None) or {"GET"}
            path = getattr(route, "path", "") or getattr(route, "path_format", "")
            full_path = full_prefix.rstrip("/") + "/" + path.lstrip("/") if path else full_prefix
            for method in methods:
                key = (method, full_path)
                if key in seen_routes:
                    logger.warning(
                        "Duplicate route registration detected: %s %s (module '%s')",
                        method,
                        full_path,
                        manifest.name,
                    )
                seen_routes.add(key)
        app.include_router(router, prefix=full_prefix, tags=list(manifest.tags))
        logger.info("Registered module '%s' at %s", manifest.name, full_prefix)
