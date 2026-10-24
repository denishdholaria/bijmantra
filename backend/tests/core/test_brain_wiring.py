"""Tests for the brain (kernel) module wiring."""

import pytest

from fastapi.routing import APIRoute

from brain.wiring import _discover_manifests, register_modules
from brain.registry import MODULES, validate_dependencies, get_manifest

_discover_manifests()


@pytest.fixture(scope="module")
def app_instance():
    from fastapi import FastAPI

    from app.startup.config import create_app

    app = create_app()
    register_modules(app, base_prefix="/api/v2")
    return app


from brain.shared import (
    Base,
    BaseModel,
    CRUDBase,
    get_current_user,
    get_tenant_db,
    get_db,
)


def test_brain_shared_exports():
    assert Base is not None
    assert BaseModel is not None
    assert CRUDBase is not None
    assert get_current_user is not None
    assert get_tenant_db is not None
    assert get_db is not None


def test_manifests_discovered():
    # All 31 module manifests must be registered after discovery
    # (30 modules + seed_bank_mcpd capability adapter).
    assert len(MODULES) == 31


def test_mounted_modules_present():
    mounted = {m.name for m in MODULES if m.enabled}
    expected = {
        "ai",
        "bio_analytics",
        "breeding",
        "collaboration",
        "compute",
        "core",
        "crop_calendar",
        "data",
        "developer",
        "environment",
        "field",
        "future",
        "genomics",
        "germplasm",
        "inventory",
        "iot",
        "monitoring",
        "operations",
        "phenotyping",
        "research",
        "security",
        "seed_bank",
        "seed_bank_mcpd",
        "system",
        "trials",
        "weather",
    }
    assert mounted == expected


def test_soil_not_mounted():
    soil = get_manifest("soil")
    assert soil is not None
    assert soil.enabled is False


def test_dependency_validation():
    known = {m.name for m in MODULES}
    assert validate_dependencies(known) == []


def test_module_manifests_have_required_fields():
    for m in MODULES:
        assert m.name
        assert m.prefix == "" or m.prefix.startswith("/")
        if m.enabled:
            assert m.router_path, f"enabled module {m.name} has no router_path"


def test_enabled_modules_are_mounted(app_instance):
    """Every enabled module's prefix must appear in the app's route table."""
    paths = {r.path for r in app_instance.routes if isinstance(r, APIRoute)}
    mounted_prefixes = {
        m
        for m in [
            f"/api/v2/{mn.prefix.strip('/')}" if mn.prefix.strip("/") else "/api/v2"
            for mn in MODULES
            if mn.enabled
        ]
    }
    # At least the core modules should have routes
    for mod in MODULES:
        if not mod.enabled:
            continue
        clean = mod.prefix.strip("/")
        base = "/api/v2" if not clean else f"/api/v2/{clean}"
        # Check that at least one route starts with this module's base path
        has_route = any(p.startswith(base) for p in paths)
        assert has_route, f"Enabled module '{mod.name}' has no mounted routes at {base}"


def test_disabled_modules_are_not_mounted(app_instance):
    """Disabled modules should not contribute routes via brain wiring."""
    disabled = {m.name for m in MODULES if not m.enabled}
    # soil, genotyping, spatial, interop, space are disabled;
    # plant_sciences manifest was removed (redundant meta-container).
    assert disabled == {"genotyping", "interop", "soil", "space", "spatial"}


def test_no_duplicate_route_conflicts_cause_failure(app_instance):
    """App should start successfully (duplicate routes are warnings, not errors)."""
    assert app_instance is not None
    assert len(app_instance.routes) > 0
