"""
Bijmantra - BrAPI v2.1 Plant Breeding Application
FastAPI Backend with Real-time Collaboration

This is the thin app factory following the hot-file extraction protocol.
Extracted startup logic into focused modules as part of Task 16.

See:
- app/startup/middleware.py - Middleware configuration
- app/startup/database.py - Database and service initialization
- app/startup/config.py - Application factory
- app/startup/routes.py - Route registration
"""

import logging
from datetime import UTC, datetime

from fastapi import Request
from fastapi.openapi.docs import (
    get_redoc_html,
    get_swagger_ui_html,
    get_swagger_ui_oauth2_redirect_html,
)
from fastapi.responses import HTMLResponse
from sqlalchemy import text

from app.core.config import settings
from app.startup.config import create_app, mount_socketio
from app.startup.middleware import configure_all_middleware
from app.startup.routes import register_all_routes


logger = logging.getLogger(__name__)

# Create FastAPI app
app = create_app()

# Configure middleware
configure_all_middleware(app)

# Mount Socket.IO
mount_socketio(app)

# =============================================================================
# DOCUMENTATION ROUTES WITH CSP NONCE
# =============================================================================


@app.get("/docs", include_in_schema=False)
async def custom_swagger_ui_html(request: Request):
    """Custom Swagger UI handler that injects CSP nonce."""
    root_path = request.scope.get("root_path", "").rstrip("/")
    openapi_url = root_path + app.openapi_url
    oauth2_redirect_url = app.swagger_ui_oauth2_redirect_url
    if oauth2_redirect_url:
        oauth2_redirect_url = root_path + oauth2_redirect_url

    nonce = getattr(request.state, "csp_nonce", "")

    response = get_swagger_ui_html(
        openapi_url=openapi_url,
        title=app.title + " - Swagger UI",
        oauth2_redirect_url=oauth2_redirect_url,
        swagger_js_url="https://cdn.jsdelivr.net/npm/swagger-ui-dist@5/swagger-ui-bundle.js",
        swagger_css_url="https://cdn.jsdelivr.net/npm/swagger-ui-dist@5/swagger-ui.css",
        swagger_favicon_url="https://fastapi.tiangolo.com/img/favicon.png",
    )

    # Inject nonce into script tags
    content = response.body.decode()
    content = content.replace("<script>", f'<script nonce="{nonce}">')
    content = content.replace('<script src="', f'<script nonce="{nonce}" src="')

    return HTMLResponse(content=content)


@app.get("/docs/oauth2-redirect", include_in_schema=False)
async def swagger_ui_redirect(request: Request):
    """Custom Swagger UI OAuth2 redirect handler that injects CSP nonce."""
    nonce = getattr(request.state, "csp_nonce", "")
    response = get_swagger_ui_oauth2_redirect_html()

    # Inject nonce into script tags
    content = response.body.decode()
    content = content.replace("<script>", f'<script nonce="{nonce}">')

    return HTMLResponse(content=content)


@app.get("/redoc", include_in_schema=False)
async def custom_redoc_html(request: Request):
    """Custom ReDoc handler that injects CSP nonce."""
    root_path = request.scope.get("root_path", "").rstrip("/")
    openapi_url = root_path + app.openapi_url
    nonce = getattr(request.state, "csp_nonce", "")

    response = get_redoc_html(
        openapi_url=openapi_url,
        title=app.title + " - ReDoc",
        redoc_js_url="https://cdn.jsdelivr.net/npm/redoc@next/bundles/redoc.standalone.js",
        redoc_favicon_url="https://fastapi.tiangolo.com/img/favicon.png",
    )

    # Inject nonce into script tags
    content = response.body.decode()
    content = content.replace("<script>", f'<script nonce="{nonce}">')
    content = content.replace('<script src="', f'<script nonce="{nonce}" src="')

    return HTMLResponse(content=content)


# =============================================================================
# CORE ENDPOINTS
# =============================================================================


@app.get("/")
async def root():
    """Root endpoint"""
    return {
        "message": "Welcome to Bijmantra API",
        "version": settings.APP_VERSION,
        "brapi_version": settings.BRAPI_VERSION,
        "docs": "/docs",
    }


async def _probe_postgres_health() -> dict:
    """Probe PostgreSQL health."""
    from brain.shared import engine

    try:
        async with engine.connect() as conn:
            await conn.execute(text("SELECT 1"))
        return {"status": "healthy", "critical": True}
    except Exception as exc:
        return {
            "status": "critical",
            "critical": True,
            "error": str(exc)[:120],
        }


async def _probe_redis_health() -> dict:
    """Probe Redis health."""
    try:
        from app.core.redis import redis_client

        if redis_client.is_available and redis_client._client:
            await redis_client._client.ping()
            return {"status": "healthy", "critical": False}

        return {"status": "degraded", "critical": False, "detail": "in-memory fallback"}
    except Exception as exc:
        return {
            "status": "degraded",
            "critical": False,
            "error": str(exc)[:120],
        }


async def _probe_meilisearch_health() -> dict:
    """Probe Meilisearch health."""
    try:
        from app.core.meilisearch import meilisearch_service

        if meilisearch_service.connected and meilisearch_service.client:
            meilisearch_service.client.health()
            return {"status": "healthy", "critical": False}

        return {"status": "degraded", "critical": False, "detail": "not connected"}
    except Exception as exc:
        return {
            "status": "degraded",
            "critical": False,
            "error": str(exc)[:120],
        }


async def _probe_task_queue_health() -> dict:
    """Probe task queue health."""
    try:
        from app.services.task_queue import task_queue

        if task_queue.is_running:
            stats = task_queue.get_stats()
            return {
                "status": "healthy",
                "critical": False,
                "stats": {
                    "queue_size": stats["queue_size"],
                    "running": stats["running"],
                    "pending": stats["pending"],
                    "max_concurrent": stats["max_concurrent"],
                },
            }

        return {"status": "degraded", "critical": False, "detail": "task queue not running"}
    except Exception as exc:
        return {
            "status": "degraded",
            "critical": False,
            "error": str(exc)[:120],
        }


@app.get("/health")
async def health_check():
    """
    Dependency-aware health endpoint.

    Probes core runtime dependencies and reports overall status:
      - healthy:  all dependencies reachable
      - degraded: non-critical dependency unreachable (Redis, Meilisearch)
      - critical: critical dependency unreachable (PostgreSQL)
    """
    dependencies: dict[str, dict] = {}

    dependencies["postgres"] = await _probe_postgres_health()
    dependencies["redis"] = await _probe_redis_health()
    dependencies["meilisearch"] = await _probe_meilisearch_health()
    dependencies["task_queue"] = await _probe_task_queue_health()

    # Overall status
    statuses = [d["status"] for d in dependencies.values()]
    if "critical" in statuses:
        overall = "critical"
    elif "degraded" in statuses:
        overall = "degraded"
    else:
        overall = "healthy"

    return {
        "status": overall,
        "timestamp": datetime.now(UTC).isoformat(),
        "dependencies": dependencies,
    }


@app.get("/api/stats")
async def api_stats():
    """Return compact prototype identity without repository-completion claims."""
    return {
        "name": "Bijmantra API",
        "version": settings.APP_VERSION,
        "brapi_version": settings.BRAPI_VERSION,
        "lifecycle": "prototype",
        "status": "development",
    }


@app.get("/brapi/v2/serverinfo")
async def serverinfo():
    """BrAPI serverinfo endpoint"""
    return {
        "metadata": {
            "datafiles": [],
            "pagination": {"currentPage": 0, "pageSize": 1, "totalCount": 1, "totalPages": 1},
            "status": [{"message": "Success", "messageType": "INFO"}],
        },
        "result": {
            "calls": [],
            "contactEmail": "hello@bijmantra.org",
            "documentationURL": "https://github.com/yourusername/bijmantra",
            "location": "Global",
            "organizationName": "Bijmantra",
            "organizationURL": "https://gitlab.com/denishdholaria/bijmantraorg",
            "serverDescription": "Bijmantra - Plant Breeding Application",
            "serverName": "Bijmantra",
        },
    }


# =============================================================================
# ROUTE REGISTRATION
# =============================================================================

register_all_routes(app)

# Brain: wire self-contained modules (manifest-driven)
from brain.wiring import register_modules

register_modules(app, base_prefix="/api/v2")

# =============================================================================
# MAIN ENTRY POINT
# =============================================================================

if __name__ == "__main__":
    import uvicorn

    uvicorn.run("app.main:app", host="0.0.0.0", port=8000, reload=True)
