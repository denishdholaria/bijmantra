"""Module manifest for the interop module (auto-generated during brain migration)."""

from brain.registry import ModuleManifest, register_manifest


manifest = ModuleManifest(
    name="interop",
    prefix="/interop",
    tags=("Interop",),
    router_path="",
    models_path="app.modules.interop.models",
    permissions=("interop.read", "interop.write"),
    depends_on=(),
    enabled=False,
)

register_manifest(manifest)
