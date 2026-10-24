"""Module manifest for the security module."""

from brain.registry import ModuleManifest, register_manifest

manifest = ModuleManifest(
    name="security",
    prefix="",
    tags=("Security",),
    router_path="app.modules.security.api.router:router",
    models_path="app.modules.security.models",
    permissions=("security.read", "security.write"),
    depends_on=(),
    enabled=True,
)

register_manifest(manifest)
