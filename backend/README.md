# Legacy Python Backend Prototype

This FastAPI application is an unfinished pre-production prototype. It is retained for requirements archaeology, BrAPI and scientific-contract evidence, behavior characterization, and analysis of the boundary collisions that motivated the Rust Cell Platform.

It is **not** BijMantra's production backend, target architecture, mandatory migration source, fallback, or parity authority. Do not add destination capabilities here unless the operator explicitly requests legacy prototype work. See `/AGENTS.md` and `/.ai/decisions/ADR-001-rust-cellular-capability-fabric.md`.

## Module structure (brain kernel)

The backend follows a modular monorepo pattern wired to a central kernel:

```
brain/                          # kernel: shared primitives, manifest registry, wiring
  shared/                       # Base, BaseModel, CRUDBase, auth, DB, tenant context
  registry.py                   # ModuleManifest + registration/validation
  wiring.py                     # manifest discovery + router mounting under /api/v2
  database.py                   # engine, session, declarative Base
app/modules/<name>/             # self-contained module slices
  models.py, schemas.py, services.py, router.py (or api/ subpackage)
  manifest.py                   # module declaration (name, prefix, router, permissions, deps)
  tests/
```

All 31 modules are registered via manifests. 26 are active and mounted; 5 are
registered but disabled (genotyping, interop, plant_sciences, soil, space,
spatial) for security/ownership reasons. The `apex_router.py` god-file has
been retired; `brain.wiring.register_modules()` is the single registration
path.

## Local use

Use `uv`; do not install dependencies with `pip`, Poetry, or Conda.

```bash
cd backend
uv sync --extra dev --extra analytics --extra geo
uv run alembic upgrade head
uv run uvicorn app.main:app --reload --host 0.0.0.0 --port 8000
```

Optional ecosystem extras:

```bash
uv sync --extra ml
uv sync --extra vision
uv sync --extra memory
uv sync --extra pdf
```

Local API documentation is available at `/docs`, `/redoc`, and `/openapi.json` while the prototype is running.

## Verification

```bash
uv run pytest -m "not integration and not performance"
uv run ruff check .
uv run ruff format --check .
```

Integration and performance suites have separate environment requirements; use the corresponding root `make test-backend-*` targets.

## What to mine from this prototype

- BrAPI v2.1 and MIAPPE behavior and interoperability constraints;
- capability, permission, tenant, policy, audit, and data-scope requirements;
- scientific provenance and uncertainty requirements;
- domain vocabulary and workflow evidence;
- tests that reveal important behavior;
- shared-table, shared-service, route, model, and god-file collision patterns.

Existing folders such as `app/api`, `app/domains`, `app/modules`, `app/services`, `app/models`, and `app/crud` describe this prototype only. They do not prescribe cell types, data ownership, or the source layout of the future Rust platform.

Repository size and route counts are not project-progress or production-readiness measures.
