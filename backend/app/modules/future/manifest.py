"""Module manifest for the future module."""

from brain.registry import ModuleManifest, register_manifest

manifest = ModuleManifest(
    name="future",
    prefix="/future",
    tags=("Future",),
    router_path="app.modules.future.api.router:router",
    models_path="app.modules.future.models",
    permissions=("future.read", "future.write"),
    depends_on=(),
    enabled=True,
)

register_manifest(manifest)
