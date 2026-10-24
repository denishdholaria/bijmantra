"""IoT domain router aggregator."""

from fastapi import APIRouter

from . import (
    devices,
    telemetry,
)


router = APIRouter()

# Include all IoT domain routers
router.include_router(devices.router, tags=["IoT"])
router.include_router(telemetry.router, tags=["IoT"])

iot_router = router
