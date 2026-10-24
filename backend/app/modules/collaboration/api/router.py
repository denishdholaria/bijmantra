"""
Collaboration domain router aggregator.

Composes all collaboration-related routers into a single mountable router.
"""

from fastapi import APIRouter

from . import (
    activity,
    collaboration,
    collaboration_hub,
    forums,
    notifications,
    team_management,
    workflows,
)

router = APIRouter()

# Include all collaboration domain routers
router.include_router(collaboration.router, tags=["Collaboration"])
router.include_router(collaboration_hub.router, tags=["Collaboration Hub"])
router.include_router(forums.router, tags=["Forums"])
router.include_router(team_management.router, tags=["Team Management"])
router.include_router(activity.router, tags=["Activity"])
router.include_router(notifications.router, tags=["Notifications"])
router.include_router(workflows.router, tags=["Workflows"])

collaboration_router = router
