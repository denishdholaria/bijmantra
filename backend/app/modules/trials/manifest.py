"""Module manifest for the trials module."""

from brain.registry import ModuleManifest, register_manifest

manifest = ModuleManifest(
    name="trials",
    prefix="",
    tags=("Trials",),
    router_path="app.modules.trials.api.router:router",
    models_path="app.modules.trials.models",
    permissions=("trials.read", "trials.write"),
    depends_on=(),
    enabled=True,
)

register_manifest(manifest)
