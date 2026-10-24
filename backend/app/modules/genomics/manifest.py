"""Module manifest for the genomics module (auto-generated during brain migration)."""

from brain.registry import ModuleManifest, register_manifest


manifest = ModuleManifest(
    name="genomics",
    prefix="",
    tags=("Genomics",),
    router_path="app.modules.genomics.api.router:router",
    models_path="app.modules.genomics.models",
    permissions=("genomics.read", "genomics.write"),
    depends_on=(),
    enabled=True,
)

register_manifest(manifest)
