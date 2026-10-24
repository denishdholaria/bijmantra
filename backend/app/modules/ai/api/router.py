"""AI domain router aggregator."""

from fastapi import APIRouter

from . import (
    ai_configuration,
    chat,
    devguru,
    nim_proxy,
    vector,
    veena_ai,
    voice,
    workbench,
)


router = APIRouter()

# AI Configuration
router.include_router(ai_configuration.router, tags=["AI Configuration"])

# Chat (legacy prototype surface)
router.include_router(chat.router, tags=["REEVU AI"])

# REEVU Workbench case files and approval gates
router.include_router(workbench.router, tags=["REEVU Workbench"])

# DevGuru PhD Mentor
router.include_router(devguru.router, tags=["DevGuru PhD Mentor"])

# NVIDIA NIM proxy (server-side key, never browser-facing)
router.include_router(nim_proxy.router, tags=["NVIDIA NIM"])

# Vector Search
router.include_router(vector.router, tags=["Vector Search"])

# Veena AI (Cognitive)
router.include_router(veena_ai.router, tags=["REEVU Cognitive"])

# Voice
router.include_router(voice.router, tags=["REEVU Voice"])

ai_router = router
