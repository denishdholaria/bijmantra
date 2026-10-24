"""Module manifest for the ai module (auto-generated during brain migration)."""

from brain.registry import ModuleManifest, register_manifest


manifest = ModuleManifest(
    name="ai",
    prefix="",
    tags=("Ai",),
    router_path="app.modules.ai.api.router:router",
    models_path="app.modules.ai.models",
    permissions=("ai.read", "ai.write"),
    depends_on=(),
    enabled=True,
)

register_manifest(manifest)
