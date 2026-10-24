"""Phenotyping domain router aggregator."""

import logging

from fastapi import APIRouter

from . import (
    image_analysis,
    performance_ranking,
    phenology,
    phenotype,
    phenotype_comparison,
    vision,
)


logger = logging.getLogger(__name__)

router = APIRouter()

# Include all phenotyping domain routers
router.include_router(phenotype.router, tags=["Phenotype Analysis"])
router.include_router(phenotype_comparison.router, tags=["Phenotype Comparison"])
router.include_router(phenology.router, tags=["Phenology Tracker"])

# Image processing is optional (requires cv2 dependencies)
try:
    from . import image

    router.include_router(image.router, tags=["Image Processing"])
except Exception as image_import_error:
    logger.warning(
        "Image processing routes disabled due to missing dependencies: %s", image_import_error
    )

router.include_router(image_analysis.router, tags=["Image Analysis"])
router.include_router(vision.router, tags=["Vision Training Ground"])
router.include_router(performance_ranking.router, tags=["Performance Ranking"])

phenotyping_router = router
