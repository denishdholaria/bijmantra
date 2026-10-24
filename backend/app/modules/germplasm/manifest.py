"""Module manifest for the germplasm module (auto-generated during brain migration)."""

from brain.registry import ModuleManifest, register_manifest


manifest = ModuleManifest(
    name="germplasm",
    prefix="",
    tags=("Germplasm",),
    router_path="app.modules.germplasm.api.router:router",
    models_path="app.modules.germplasm.models",
    permissions=("germplasm.read", "germplasm.write"),
    depends_on=(),
    enabled=True,
)

register_manifest(manifest)
