"""
Research Domain Router Aggregator
Composes all research-related routers into a single mountable router
"""

from fastapi import APIRouter

from . import (
    cost_analysis,
    economics,
    impact,
    insights,
    ontology,
    proposals,
    reports,
    search,
    yield_gap,
)

router = APIRouter()

# Research domain routers
router.include_router(cost_analysis.router, tags=["Cost Analysis"])
router.include_router(economics.router, tags=["Economics"])
router.include_router(impact.router, tags=["Impact"])
router.include_router(insights.router, tags=["AI Insights"])
router.include_router(ontology.router, tags=["Trait Ontology"])
router.include_router(proposals.router, tags=["Proposals"])
router.include_router(reports.router, tags=["Reports"])
router.include_router(search.router, tags=["Search"])
router.include_router(yield_gap.router, tags=["Yield Gap Analysis"])

research_router = router
