#!/usr/bin/env python3
"""Generate the frozen polyglot OpenAPI 3.1 contract (deterministic)."""
import json

REF = lambda name: {"$ref": f"#/components/schemas/{name}"}  # noqa: E731
XREQ = {"$ref": "#/components/parameters/XRequestId"}


def detail_ops(view):
    return {
        "200": {
            "description": f"The matching {view.lower()}",
            "content": {"application/json": {"schema": REF(view)}},
        },
        "401": {"$ref": "#/components/responses/Error"},
        "403": {"$ref": "#/components/responses/Error"},
        "404": {"$ref": "#/components/responses/Error"},
        "422": {"$ref": "#/components/responses/Error"},
    }


def list_params(extra=()):
    return [
        {"name": "search", "in": "query", "required": False,
         "schema": {"type": "string"},
         "description": "Literal prefix match on code."},
        *extra,
        {"name": "page", "in": "query", "required": False,
         "schema": {"type": "integer", "minimum": 1, "default": 1}},
        {"name": "pageSize", "in": "query", "required": False,
         "schema": {"type": "integer", "minimum": 1, "maximum": 200, "default": 50},
         "description": "Larger requests are clamped to 200."},
        XREQ,
    ]


JOB_EXTRA = (
    {"name": "method", "in": "query", "required": False,
     "schema": {"type": "string", "enum": ["gdd-delegated", "gdd-delegated-corn"]},
     "description": "Exact method filter."},
)

paths = {
    "/health": {"get": {"summary": "Liveness probe for the polyglot boundary",
        "responses": {"200": {"description": "Boundary is serving", "content": {
            "application/json": {"schema": REF("Health")}}}}}},
    "/ready": {"get": {"summary": "Readiness probe: store reachable",
        "responses": {
            "200": {"description": "Safe to serve", "content": {
                "application/json": {"schema": REF("Ready")}}},
            "503": {"$ref": "#/components/responses/Error"}}}},
    "/metrics": {"get": {"summary": "Bounded-label request and denial counters (Prometheus text format)",
        "responses": {"200": {"description": "Counter exposition; labels are method/route/status/denial_code only",
            "content": {"text/plain": {"schema": {"type": "string"}}}}}}},
    "/api/v2/polyglot/jobs": {
        "get": {
            "summary": "Tenant-scoped, paginated job registry in byte/codepoint order",
            "parameters": list_params(JOB_EXTRA),
            "responses": {
                "200": {"description": "Byte-ordered page under the given filter",
                        "content": {"application/json": {"schema": REF("JobList")}}},
                "401": {"$ref": "#/components/responses/Error"},
                "403": {"$ref": "#/components/responses/Error"},
                "503": {"$ref": "#/components/responses/Error"},
            },
        },
        "post": {
            "summary": "Submit one delegated thermal-time job idempotently; Rust recomputes before commit",
            "parameters": [XREQ],
            "requestBody": {"required": True, "content": {
                "application/json": {"schema": REF("SubmitJob")}}},
            "responses": {
                "200": {"description": "Job submitted (replayed=false) or an identical earlier submission replayed (replayed=true)",
                        "content": {"application/json": {"schema": REF("Job")}}},
                "401": {"$ref": "#/components/responses/Error"},
                "403": {"$ref": "#/components/responses/Error"},
                "409": {"$ref": "#/components/responses/Error"},
                "413": {"$ref": "#/components/responses/Error"},
                "422": {"$ref": "#/components/responses/Error"},
                "429": {"$ref": "#/components/responses/Error"},
                "503": {"$ref": "#/components/responses/Error"},
            },
        },
    },
    "/api/v2/polyglot/jobs/by-code/{code}": {
        "get": {
            "summary": "One job by curator-assigned code within the tenant's scope",
            "parameters": [
                {"name": "code", "in": "path", "required": True,
                 "schema": {"type": "string"}},
                XREQ,
            ],
            "responses": detail_ops("Job"),
        }
    },
    "/api/v2/polyglot/jobs/{publicId}": {
        "get": {
            "summary": "One job by public id within the tenant's scope, with inputs and provenance for recomputation",
            "parameters": [
                {"name": "publicId", "in": "path", "required": True,
                 "schema": {"type": "string", "format": "uuid"}},
                XREQ,
            ],
            "responses": detail_ops("Job"),
        }
    },
}

schemas = {
    "Health": {"type": "object", "required": ["status", "cellType", "productionAuthority"],
               "properties": {"status": {"type": "string", "const": "ok"},
                              "cellType": {"type": "string",
                                           "const": "cell_type.polyglot_worker"},
                              "productionAuthority": {"type": "boolean", "const": False}}},
    "Ready": {"type": "object", "required": ["status", "cellType"],
              "properties": {"status": {"type": "string", "const": "ready"},
                             "cellType": {"type": "string",
                                          "const": "cell_type.polyglot_worker"}}},
    "DailyInput": {"type": "object", "required": ["tmaxMilli", "tminMilli"],
        "properties": {"tmaxMilli": {"type": "integer",
                                     "minimum": -100000, "maximum": 100000,
                                     "description": "Milli-degrees Celsius; tmax >= tmin or the day is rejected"},
                       "tminMilli": {"type": "integer",
                                     "minimum": -100000, "maximum": 100000}}},
    "SubmitJob": {"type": "object",
        "required": ["code", "method", "baseTempMilli", "daily", "idempotencyKey"],
        "properties": {
            "code": {"type": "string"},
            "method": {"type": "string",
                       "enum": ["gdd-delegated", "gdd-delegated-corn"]},
            "baseTempMilli": {"type": "integer",
                              "minimum": -50000, "maximum": 50000,
                              "description": "Base temperature in milli-degrees Celsius"},
            "upperCapMilli": {"type": "integer",
                              "minimum": -100000, "maximum": 100000,
                              "description": "McMaster-Wilhelm only; rejected for corn-specific"},
            "daily": {"type": "array", "minItems": 1, "maxItems": 366,
                      "items": {"$ref": "#/components/schemas/DailyInput"}},
            "sourceRefs": {"type": "array", "maxItems": 16,
                           "items": {"type": "string", "format": "uuid"},
                           "description": "Opaque public ids of accepted source facts; stored, never resolved"},
            "assumptions": {"type": "string",
                            "description": "Caller assumptions; the kernel default text is stored when absent"},
            "timeoutMs": {"type": "integer", "minimum": 100, "maximum": 30000,
                          "default": 5000,
                          "description": "Per-attempt worker wall-clock budget, enforced by kill"},
            "idempotencyKey": {"type": "string"},
            "publicId": {"type": "string", "format": "uuid"}}},
    "Job": {"type": "object",
        "required": ["publicId", "code", "method", "workerContract", "kernelVersion",
                     "baseTempMilli", "daily", "sourceRefs", "assumptions",
                     "totalGddMilli", "daysTotal", "daysPositive",
                     "inputsDigest", "workerDigest", "attempts", "durationMs", "replayed"],
        "properties": {
            "publicId": {"type": "string", "format": "uuid"},
            "code": {"type": "string"},
            "method": {"type": "string",
                       "enum": ["gdd-delegated", "gdd-delegated-corn"]},
            "workerContract": {"type": "string", "const": "python-worker-gdd-1"},
            "kernelVersion": {"type": "string", "const": "thermal-time-gdd-1"},
            "baseTempMilli": {"type": "integer"},
            "upperCapMilli": {"type": "integer"},
            "daily": {"type": "array",
                      "items": {"$ref": "#/components/schemas/DailyInput"}},
            "sourceRefs": {"type": "array", "items": {"type": "string", "format": "uuid"}},
            "assumptions": {"type": "string"},
            "totalGddMilli": {"type": "integer", "minimum": 0,
                              "description": "Rust-recomputed; the worker's number commits only on exact match"},
            "daysTotal": {"type": "integer", "minimum": 1},
            "daysPositive": {"type": "integer", "minimum": 0},
            "uncertaintyMilli": {"type": ["integer", "null"],
                                 "description": "Null means deterministic-exact"},
            "inputsDigest": {"type": "string",
                             "description": "SHA-256 over the canonical input encoding"},
            "workerDigest": {"type": "string",
                             "description": "SHA-256 of the worker script verified before dispatch"},
            "attempts": {"type": "integer", "minimum": 1, "maximum": 2},
            "durationMs": {"type": "integer", "minimum": 0},
            "replayed": {"type": "boolean"}}},
    "JobList": {"type": "object", "required": ["data", "pagination"],
        "properties": {"data": {"type": "array", "items": REF("Job")},
                       "pagination": REF("Pagination")}},
    "Pagination": {"type": "object", "required": ["page", "pageSize", "total"],
        "properties": {"page": {"type": "integer", "minimum": 1},
                       "pageSize": {"type": "integer", "minimum": 1, "maximum": 200},
                       "total": {"type": "integer", "minimum": 0}}},
    "DenialCode": {"type": "string", "enum": [
        "unauthorized", "tenant_scope", "not_writer", "shard_mismatch",
        "capability_not_owned_by_cell", "idempotency_conflict", "epoch_stale",
        "ambiguous_authority", "lease_expired", "autonomy_window_expired",
        "control_plane_unreachable", "storage_unavailable", "event_backlog_exceeded",
        "invalid_input", "not_found", "rate_limited", "not_ready"]},
    "ErrorBody": {"type": "object", "required": ["success", "error"],
        "properties": {"success": {"type": "boolean", "const": False},
                       "error": {"type": "object", "required": ["code", "message"],
                                 "properties": {
                                     "code": {"$ref": "#/components/schemas/DenialCode"},
                                     "message": {"type": "string",
                                                 "description": "Human-readable detail; not a contract"}}}}},
}

doc = {
    "openapi": "3.1.0",
    "info": {
        "title": "BijMantra Polyglot Worker Cell - Public API",
        "version": "v1",
        "description": (
            "Frozen public contract of the polyglot worker cell "
            "(cell_type.polyglot_worker). Deterministic thermal-time job results "
            "delegated to an isolated Python subprocess under worker contract "
            "python-worker-gdd-1, committed only on exact Rust recompute match. "
            "The worker receives scoped JSON inputs on stdin with a scrubbed "
            "environment and no database or broker authority; per-job timeout is "
            "enforced by kill, retries are bounded to one retry for crash/timeout "
            "only, and artifact identity plus result freshness are verified before "
            "commit. Source refs are stored opaque and never resolved. Shapes are "
            "cell-owned; BrAPI remains an adapter over cell contracts. No "
            "update/delete in this slice; the registry is append-only. Denials are "
            "stable codes; clients must not parse the message text. Every response "
            "carries an x-request-id header (echoed when the client sends a safe "
            "value, otherwise server-minted)."
        ),
    },
    "servers": [{"url": "http://localhost:8089", "description": "local polyglot gateway"}],
    "security": [{"bearerAuth": []}],
    "paths": paths,
    "components": {
        "securitySchemes": {"bearerAuth": {
            "type": "http", "scheme": "bearer", "bearerFormat": "JWT",
            "description": "Provider-neutral OIDC access token verified against the issuer JWKS. In development only, with BIJMANTRA_DEV_TRUST_HEADERS=1, x-tenant-id and x-actor-id are trusted instead."}},
        "parameters": {"XRequestId": {
            "name": "x-request-id", "in": "header", "required": False,
            "schema": {"type": "string", "maxLength": 128,
                       "pattern": "^[A-Za-z0-9._-]+$"},
            "description": "Client correlation id; unsafe values are replaced by a server-minted id. Echoed on every response."}},
        "responses": {"Error": {
            "description": "Stable denial envelope; the stable code also travels in the x-denial-code response header",
            "headers": {
                "x-denial-code": {"description": "The same stable code as the body, for middleware and operator joins",
                                  "schema": {"$ref": "#/components/schemas/DenialCode"}},
                "x-request-id": {"description": "Echoed or server-minted correlation id",
                                 "schema": {"type": "string"}}},
            "content": {"application/json": {"schema": {"$ref": "#/components/schemas/ErrorBody"}}}}},
        "schemas": schemas,
    },
}

with open("boundary-polyglot/openapi/polyglot-v1.json", "w") as f:
    json.dump(doc, f, indent=2)
    f.write("\n")
print("wrote", len(json.dumps(doc)), "bytes;", len(paths), "paths")
