"""Module manifest for the genotyping module (auto-generated during brain migration)."""

from brain.registry import ModuleManifest, register_manifest


manifest = ModuleManifest(
    name="genotyping",
    prefix="/genotyping",
    tags=("Genotyping",),
    router_path="",
    models_path="",
    permissions=("genotyping.read", "genotyping.write"),
    depends_on=(),
    enabled=False,
)

register_manifest(manifest)
