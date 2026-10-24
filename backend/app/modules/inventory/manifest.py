"""Module manifest for the inventory module."""

from brain.registry import ModuleManifest, register_manifest

manifest = ModuleManifest(
    name="inventory",
    prefix="",
    tags=("Inventory",),
    router_path="app.modules.inventory.api.router:router",
    models_path="app.modules.inventory.models",
    permissions=("inventory.read", "inventory.write"),
    depends_on=(),
    enabled=True,
)

register_manifest(manifest)
