"""Module manifest for the phenotyping module (auto-generated during brain migration)."""

from brain.registry import ModuleManifest, register_manifest


manifest = ModuleManifest(
    name="phenotyping",
    prefix="",
    tags=("Phenotyping",),
    router_path="app.modules.phenotyping.api.router:router",
    models_path="app.modules.phenotyping.models",
    permissions=("phenotyping.read", "phenotyping.write"),
    depends_on=(),
    enabled=True,
)

register_manifest(manifest)
