"""Module manifest for the spatial module (auto-generated during brain migration)."""

from brain.registry import ModuleManifest, register_manifest


manifest = ModuleManifest(
    name="spatial",
    prefix="/spatial",
    tags=("Spatial",),
    router_path="",
    models_path="app.modules.spatial.models",
    permissions=("spatial.read", "spatial.write"),
    depends_on=(),
    enabled=False,
)

register_manifest(manifest)
