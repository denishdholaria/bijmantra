"""Module manifest for the space module (auto-generated during brain migration)."""

from brain.registry import ModuleManifest, register_manifest


manifest = ModuleManifest(
    name="space",
    prefix="/space",
    tags=("Space",),
    router_path="",
    models_path="",
    permissions=("space.read", "space.write"),
    depends_on=(),
    enabled=False,
)

register_manifest(manifest)
