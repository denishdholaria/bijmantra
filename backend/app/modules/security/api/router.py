"""
Security domain router aggregator
Combines all security-related routers: RBAC, RLS, security audit, RAKSHAKA, PRAHARI, and compliance
"""

from fastapi import APIRouter

from . import (
    audit,
    rbac,
    rls,
    security_audit,
    rakshaka,
    prahari,
    compliance,
    sso,
)

router = APIRouter()

# Audit Trail
router.include_router(audit.router, tags=["Audit"])

# RBAC (Role-Based Access Control)
router.include_router(rbac.router, tags=["RBAC"])

# RLS (Row-Level Security)
router.include_router(rls.router, tags=["Row-Level Security"])

# Security Audit
router.include_router(security_audit.router, tags=["Security Audit"])

# RAKSHAKA Self-Healing Security
router.include_router(rakshaka.router, tags=["RAKSHAKA Self-Healing"])

# PRAHARI Defense System
router.include_router(prahari.router, tags=["PRAHARI Defense"])

# Compliance
router.include_router(compliance.router, tags=["Compliance"])

# Single Sign-On
router.include_router(sso.router, tags=["Single Sign-On"])

security_router = router
