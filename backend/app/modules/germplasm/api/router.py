"""
Germplasm domain router aggregator.

This module aggregates all germplasm-related routers into a single router
for mounting in the apex router.
"""

from fastapi import APIRouter

from . import (
    genetic_diversity,
    genetic_gain,
    germplasm_collection,
    germplasm_comparison,
    germplasm_search,
    grin,
    passport,
    pedigree,
)


router = APIRouter()

# Include all germplasm domain routers
router.include_router(genetic_diversity.router, tags=["Genetic Diversity"])
router.include_router(genetic_gain.router, tags=["Genetic Gain"])
router.include_router(germplasm_collection.router, tags=["Germplasm Collections"])
router.include_router(germplasm_comparison.router, tags=["Germplasm Comparison"])
router.include_router(germplasm_search.router, tags=["Germplasm Search"])
router.include_router(grin.router, tags=["GRIN-Global Integration"])
router.include_router(passport.router, tags=["Germplasm Passport"])
router.include_router(pedigree.router, tags=["Pedigree Analysis"])

germplasm_router = router
