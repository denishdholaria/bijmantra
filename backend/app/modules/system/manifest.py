"""Module manifest for the system module."""

from brain.registry import ModuleManifest, register_manifest

manifest = ModuleManifest(
    name="system",
    prefix="",
    tags=("System",),
    router_path="app.modules.system.api.router:router",
    models_path="app.modules.system.models",
    permissions=("system.read", "system.write"),
    depends_on=(),
    enabled=True,
)

register_manifest(manifest)
