"""Developer domain router aggregator."""

from fastapi import APIRouter

from . import chaitanya, dispatch

router = APIRouter()

# CHAITANYA orchestrator endpoints
router.include_router(
    chaitanya.router,
    tags=["CHAITANYA Orchestrator"]
)

# Dispatch management endpoints
router.include_router(
    dispatch.router,
    tags=["Dispatch Management"]
)

developer_router = router
