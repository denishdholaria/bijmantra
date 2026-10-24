"""Module manifest for the data module."""

from brain.registry import ModuleManifest, register_manifest

manifest = ModuleManifest(
    name="data",
    prefix="",
    tags=("Data",),
    router_path="app.modules.data.api.router:router",
    models_path="app.modules.data.models",
    permissions=("data.read", "data.write"),
    depends_on=(),
    enabled=True,
)

register_manifest(manifest)
