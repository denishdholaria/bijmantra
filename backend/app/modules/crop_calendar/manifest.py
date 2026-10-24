"""Module manifest for the crop calendar module."""

from brain.registry import ModuleManifest, register_manifest


manifest = ModuleManifest(
    name="crop_calendar",
    prefix="/crop-calendar",
    tags=("Crop Calendar",),
    router_path="app.modules.crop_calendar.router:router",
    models_path="app.modules.crop_calendar.models",
    permissions=("crop_calendar.read", "crop_calendar.write"),
    depends_on=(),
)

register_manifest(manifest)
