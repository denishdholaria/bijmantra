"""Monitoring domain router aggregator."""

from fastapi import APIRouter

from . import (
    monitoring,
    performance,
    workers,
)


router = APIRouter()

router.include_router(monitoring.router, tags=["Monitoring"])
router.include_router(performance.router, tags=["Performance Optimization"])
router.include_router(workers.router, tags=["Workers"])

monitoring_router = router
