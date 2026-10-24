"""Module manifest for the collaboration module."""

from brain.registry import ModuleManifest, register_manifest

manifest = ModuleManifest(
    name="collaboration",
    prefix="",
    tags=("Collaboration",),
    router_path="app.modules.collaboration.api.router:router",
    models_path="app.modules.collaboration.models",
    permissions=("collaboration.read", "collaboration.write"),
    depends_on=(),
    enabled=True,
)

register_manifest(manifest)
