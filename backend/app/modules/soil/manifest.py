"""Module manifest for the soil module.

NOTE: intentionally not mounted yet. The module lacks organization_id model
boundary, tenant DB dependency, and auth dependency. See apex_router note.
"""

from brain.registry import ModuleManifest, register_manifest


manifest = ModuleManifest(
    name="soil",
    prefix="/soil",
    tags=("Soil",),
    router_path="app.modules.soil.router:router",
    models_path="app.modules.soil.models",
    permissions=("soil.read", "soil.write"),
    depends_on=(),
    enabled=False,
)

register_manifest(manifest)
