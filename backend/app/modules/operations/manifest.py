"""Module manifest for the operations module."""

from brain.registry import ModuleManifest, register_manifest

manifest = ModuleManifest(
    name="operations",
    prefix="",
    tags=("Operations",),
    router_path="app.modules.operations.api.router:router",
    models_path="app.modules.operations.models",
    permissions=("operations.read", "operations.write"),
    depends_on=(),
    enabled=True,
)

register_manifest(manifest)
