"""Trials domain router aggregator."""
from fastapi import APIRouter

from . import (
    stability_analysis,
    trial_design,
    trial_network,
    trial_planning,
    trial_summary,
)

router = APIRouter()

router.include_router(stability_analysis.router, tags=["Stability Analysis"])
router.include_router(trial_design.router, tags=["Trial Design"])
router.include_router(trial_network.router, tags=["Trial Network"])
router.include_router(trial_planning.router, tags=["Trial Planning"])
router.include_router(trial_summary.router, tags=["Trial Summary"])

trials_router = router
