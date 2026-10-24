"""Module manifest for the environment module (auto-generated during brain migration)."""

from brain.registry import ModuleManifest, register_manifest


manifest = ModuleManifest(
    name="environment",
    prefix="",
    tags=("Environment",),
    router_path="app.modules.environment.api.router:router",
    models_path="app.modules.environment.models",
    permissions=("environment.read", "environment.write"),
    depends_on=(),
    enabled=True,
)

register_manifest(manifest)
