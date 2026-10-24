"""Module manifest for the breeding module (auto-generated during brain migration)."""

from brain.registry import ModuleManifest, register_manifest


manifest = ModuleManifest(
    name="breeding",
    prefix="",
    tags=("Breeding",),
    router_path="app.modules.breeding.api.router:router",
    models_path="app.modules.breeding.models",
    permissions=("breeding.read", "breeding.write"),
    depends_on=(),
    enabled=True,
)

register_manifest(manifest)
