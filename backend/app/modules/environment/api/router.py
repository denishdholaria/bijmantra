"""
Environment Domain Router Aggregator
Combines all environment-related endpoints: weather, climate, carbon, emissions, environmental physics.
"""

from fastapi import APIRouter

from . import (
    carbon,
    climate,
    emissions,
    environmental,
    weather,
)


router = APIRouter()

# Weather & Climate
router.include_router(weather.router, tags=["Weather Intelligence"])
router.include_router(climate.router, tags=["Climate Analysis"])

# Carbon & Emissions
router.include_router(carbon.router, tags=["Carbon Monitoring"])
router.include_router(emissions.router, tags=["Emissions Tracking"])

# Environmental Physics
router.include_router(environmental.router, prefix="/environmental", tags=["Environmental Physics"])

environment_router = router
