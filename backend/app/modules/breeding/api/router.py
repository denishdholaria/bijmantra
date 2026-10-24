"""
Breeding Domain Router Aggregator

Composes all breeding-related routers into a single mountable router.
"""

from fastapi import APIRouter

from . import (
    breeding_pipeline,
    breeding_value,
    crosses,
    crossing_planner,
    doubled_haploid,
    parent_selection,
    progeny,
    selection,
    selection_decisions,
    speed_breeding,
)


router = APIRouter()

# Include all breeding domain routers
router.include_router(breeding_pipeline.router, tags=["Breeding Pipeline"])
router.include_router(breeding_value.router, tags=["Breeding Value"])
router.include_router(crosses.router, tags=["Cross Prediction"])
router.include_router(crossing_planner.router, tags=["Crossing Planner"])
router.include_router(doubled_haploid.router, tags=["Doubled Haploid"])
router.include_router(parent_selection.router, tags=["Parent Selection"])
router.include_router(progeny.router, tags=["Progeny"])
router.include_router(selection.router, tags=["Selection Index"])
router.include_router(selection_decisions.router, tags=["Selection Decisions"])
router.include_router(speed_breeding.router, tags=["Speed Breeding"])

breeding_router = router
