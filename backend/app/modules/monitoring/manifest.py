"""Module manifest for the monitoring module."""

from brain.registry import ModuleManifest, register_manifest


manifest = ModuleManifest(
    name="monitoring",
    prefix="",
    tags=("Monitoring",),
    router_path="app.modules.monitoring.api.router:router",
    models_path="app.modules.monitoring.models",
    permissions=("monitoring.read", "monitoring.write"),
    depends_on=(),
    enabled=True,
)

register_manifest(manifest)
