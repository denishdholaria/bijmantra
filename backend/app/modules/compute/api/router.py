"""Compute domain router aggregator."""
from fastapi import APIRouter

from . import (
    analytics,
    biosimulation,
    calculators,
    compute,
    mixed_model,
    simulation,
    statistics,
)

router = APIRouter()

router.include_router(compute.router, tags=["Compute Engine"])
router.include_router(analytics.router, tags=["Analytics"])
router.include_router(calculators.router, tags=["Calculators"])
router.include_router(mixed_model.router, tags=["Mixed Models"])
router.include_router(statistics.router, tags=["Statistics"])
router.include_router(biosimulation.router, tags=["Biosimulation"])
router.include_router(simulation.router, tags=["Simulation"])

compute_router = router
