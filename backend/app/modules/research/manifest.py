"""Module manifest for the research module."""

from brain.registry import ModuleManifest, register_manifest

manifest = ModuleManifest(
    name="research",
    prefix="",
    tags=("Research",),
    router_path="app.modules.research.api.router:router",
    models_path="app.modules.research.models",
    permissions=("research.read", "research.write"),
    depends_on=(),
    enabled=True,
)

register_manifest(manifest)
