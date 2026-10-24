"""
Operations Domain Router
Aggregates all operations-related endpoints
"""

import logging
from fastapi import APIRouter

from . import (
    abiotic,
    agronomy,
    crop_health,
    disease,
    dock,
    dus,
    events,
    mta,
    quality,
    resource_management,
    sensors,
    social,
    tasks,
    vault_sensors,
)

logger = logging.getLogger(__name__)

router = APIRouter()

# Include all operations routers
router.include_router(abiotic.router, tags=["Abiotic Stress"])
router.include_router(agronomy.router, tags=["Agronomy"])
router.include_router(crop_health.router, tags=["Crop Health"])
router.include_router(disease.router, tags=["Disease Resistance"])
router.include_router(dock.router, tags=["Dock"])
router.include_router(dus.router, tags=["DUS Testing"])
router.include_router(events.router, tags=["Event Bus"])
router.include_router(mta.router, tags=["Material Transfer Agreements"])
router.include_router(quality.router, tags=["Quality Control"])
router.include_router(resource_management.router, tags=["Resource Management"])

# Robotics is optional (requires cv2 dependencies)
try:
    from . import robotics
    router.include_router(robotics.router, tags=["Robotics"])
except Exception as robotics_import_error:
    logger.warning("Robotics routes disabled due to missing dependencies: %s", robotics_import_error)

router.include_router(sensors.router, tags=["Sensor Networks"])
router.include_router(social.router, tags=["Social"])
router.include_router(tasks.router, tags=["Task Queue"])
router.include_router(vault_sensors.router, tags=["Vault Sensors"])

operations_router = router
