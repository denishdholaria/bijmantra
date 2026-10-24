"""Module manifest for the seed bank module."""

from brain.registry import ModuleManifest, register_manifest


manifest = ModuleManifest(
    name="seed_bank",
    prefix="/seed-bank",
    tags=("Seed Bank",),
    router_path="app.modules.seed_bank.router:router",
    models_path="app.modules.seed_bank.models",
    permissions=("seed_bank.read", "seed_bank.write"),
    depends_on=(),
)

register_manifest(manifest)


# Seed-bank MCPD capability adapter (mounted under /seed-bank/mcpd)
from brain.registry import ModuleManifest, register_manifest as _register

mcpd_manifest = ModuleManifest(
    name="seed_bank_mcpd",
    prefix="/seed-bank",
    tags=("Seed Bank MCPD",),
    router_path="app.domains.germplasm.capabilities.accession_passport.adapters.api.mcpd:router",
    models_path="",
    permissions=("germplasm.passport.manage",),
    depends_on=("seed_bank",),
    enabled=True,
)
_register(mcpd_manifest)
