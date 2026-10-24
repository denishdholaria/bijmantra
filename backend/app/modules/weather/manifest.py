"""Module manifest for the weather module."""

from brain.registry import ModuleManifest, register_manifest


manifest = ModuleManifest(
    name="weather",
    prefix="/weather",
    tags=("Weather Service",),
    router_path="app.modules.weather.router:router",
    models_path="app.modules.weather.models",
    permissions=("weather.read", "weather.write"),
    depends_on=(),
)

register_manifest(manifest)
