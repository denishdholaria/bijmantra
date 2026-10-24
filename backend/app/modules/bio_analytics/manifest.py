"""Module manifest for the bio-analytics module."""

from brain.registry import ModuleManifest, register_manifest


manifest = ModuleManifest(
    name="bio_analytics",
    prefix="/bio-analytics",
    tags=("Bio-Analytics",),
    router_path="app.modules.bio_analytics.router:router",
    models_path="app.modules.bio_analytics.models",
    permissions=("bio_analytics.read", "bio_analytics.write"),
    depends_on=(),
)

register_manifest(manifest)
