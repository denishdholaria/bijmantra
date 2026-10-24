"""Module manifest for the developer module."""

from brain.registry import ModuleManifest, register_manifest

manifest = ModuleManifest(
    name="developer",
    prefix="",
    tags=("Developer",),
    router_path="app.modules.developer.api.router:router",
    models_path="app.modules.developer.models",
    permissions=("developer.read", "developer.write"),
    depends_on=(),
    enabled=True,
)

register_manifest(manifest)
