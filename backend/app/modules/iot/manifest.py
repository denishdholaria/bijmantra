"""Module manifest for the iot module."""

from brain.registry import ModuleManifest, register_manifest


manifest = ModuleManifest(
    name="iot",
    prefix="",
    tags=("IoT",),
    router_path="app.modules.iot.api.router:router",
    models_path="app.modules.iot.models",
    permissions=("iot.read", "iot.write"),
    depends_on=(),
    enabled=True,
)

register_manifest(manifest)
