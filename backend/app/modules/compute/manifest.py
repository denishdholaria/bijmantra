"""Module manifest for the compute module."""

from brain.registry import ModuleManifest, register_manifest

manifest = ModuleManifest(
    name="compute",
    prefix="",
    tags=("Compute",),
    router_path="app.modules.compute.api.router:router",
    models_path="app.modules.compute.models",
    permissions=("compute.read", "compute.write"),
    depends_on=(),
    enabled=True,
)

register_manifest(manifest)
