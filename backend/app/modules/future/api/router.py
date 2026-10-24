"""
Future / Earth Systems Router Aggregator
Combines all "Crop Intelligence" & "Earth Systems" future endpoints.
"""

from fastapi import APIRouter

from . import (
    carbon_sequestration,
    crop_suitability,
    disease_risk_forecast,
    fertilizer_recommendation,
    gdd,
    ipm_strategy,
    irrigation_schedule,
    pest_observation,
    soil_health,
    soil_moisture,
    soil_test,
    spray_application,
    water_balance,
    yield_prediction,
)


router = APIRouter(tags=["Future - Earth Systems"])

# Crop Intelligence
router.include_router(yield_prediction.router, tags=["Yield Prediction"])
router.include_router(crop_suitability.router, tags=["Crop Suitability"])

# Growing Degree Days
router.include_router(gdd.router, tags=["Growing Degree Days"])

# Soil & Fertilizer
router.include_router(soil_test.router, prefix="/future", tags=["Soil Tests"])
router.include_router(
    fertilizer_recommendation.router, prefix="/future", tags=["Fertilizer Recommendations"]
)
router.include_router(soil_health.router, prefix="/future", tags=["Soil Health"])
router.include_router(
    carbon_sequestration.router, prefix="/future", tags=["Carbon Sequestration"]
)

# Pest & Disease
router.include_router(pest_observation.router, tags=["Pest Observations"])
router.include_router(disease_risk_forecast.router, tags=["Disease Risk Forecasts"])
router.include_router(spray_application.router, tags=["Spray Applications"])
router.include_router(ipm_strategy.router, tags=["IPM Strategies"])

# Water & Irrigation
router.include_router(
    irrigation_schedule.router, prefix="/future", tags=["Irrigation Schedules"]
)
router.include_router(water_balance.router, prefix="/future", tags=["Water Balance"])
router.include_router(soil_moisture.router, prefix="/future", tags=["Soil Moisture"])

future_router = router
