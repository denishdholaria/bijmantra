"""
Environment Domain Module

Handles weather, climate data, and environmental conditions.
"""

from .services import (
    EnvironmentalPhysicsService,
    FieldEnvironmentService,
    FieldHistory,
    GDDCalculatorService,
    GEEIntegrationService,
    InputLog,
    InputType,
    IrrigationEvent,
    IrrigationType,
    SoilProfile,
    SoilTexture,
    WeatherService,
    environmental_service,
    gdd_calculator_service,
    get_gee_service,
    weather_client,
    weather_service,
)


__all__ = [
    "EnvironmentalPhysicsService",
    "environmental_service",
    "FieldEnvironmentService",
    "FieldHistory",
    "InputLog",
    "InputType",
    "IrrigationEvent",
    "IrrigationType",
    "SoilProfile",
    "SoilTexture",
    "GDDCalculatorService",
    "gdd_calculator_service",
    "GEEIntegrationService",
    "get_gee_service",
    "weather_client",
    "WeatherService",
    "weather_service",
]
