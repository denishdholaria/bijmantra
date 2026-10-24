"""Module manifest for the field module."""

from brain.registry import ModuleManifest, register_manifest

manifest = ModuleManifest(
    name="field",
    prefix="",
    tags=("Field",),
    router_path="app.modules.field.api.router:router",
    models_path="app.modules.field.models",
    permissions=("field.read", "field.write"),
    depends_on=(),
    enabled=True,
)

register_manifest(manifest)
