"""Module manifest for the core module."""

from brain.registry import ModuleManifest, register_manifest


manifest = ModuleManifest(
    name="core",
    prefix="/core",
    tags=("Core Domain",),
    router_path="app.modules.core.router:router",
    models_path="app.modules.core.models",
    permissions=("core.read", "core.admin"),
    depends_on=(),
)

register_manifest(manifest)
