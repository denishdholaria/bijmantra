#!/usr/bin/env python3
"""Generate the frozen compute OpenAPI 3.1 contract (deterministic)."""
import json

REF = lambda name: {"$ref": f"#/components/schemas/{name}"}  # noqa: E731
XREQ = {"$ref": "#/components/parameters/XRequestId"}


def detail_ops_any():
    schema = {"oneOf": [REF("Job"), REF("ScientificJob")]}
    return {
        "200": {
            "description": "The matching job of either family",
            "content": {"application/json": {"schema": schema}},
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
     "schema": {"type": "string", "enum": [
         "mcmaster-wilhelm", "corn-specific",
         "grm-vanraden1", "gblup", "diversity", "fst", "pca",
         "selection-rank", "ld-pair", "ld-matrix", "align-global", "align-local",
         "motif-scan", "reml-ai", "blup-mme", "pedigree-relationship"]},
     "description": "Exact method filter."},
)

paths = {
    "/health": {"get": {"summary": "Liveness probe for the compute boundary",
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
    "/api/v2/compute/jobs": {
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
            "summary": "Submit one deterministic job idempotently; the kernel runs at registration",
            "description": ("Thermal-time methods (mcmaster-wilhelm, corn-specific) run the "
                            "pure-integer kernel with bit-for-bit results. Scientific methods "
                            "(grm-vanraden1, gblup, diversity, fst, pca, selection-rank, ld-pair, ld-matrix, "
                            "align-global, align-local, motif-scan, reml-ai, blup-mme) run versioned float kernels "
                            "whose results verify within the documented tolerance band. "
                            "Reads serve both families from the same routes."),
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
    "/api/v2/compute/jobs/by-code/{code}": {
        "get": {
            "summary": "One job by curator-assigned code within the tenant's scope",
            "parameters": [
                {"name": "code", "in": "path", "required": True,
                 "schema": {"type": "string"}},
                XREQ,
            ],
            "responses": detail_ops_any(),
        }
    },
    "/api/v2/compute/jobs/{publicId}": {
        "get": {
            "summary": "One job by public id within the tenant's scope, with inputs for recomputation",
            "parameters": [
                {"name": "publicId", "in": "path", "required": True,
                 "schema": {"type": "string", "format": "uuid"}},
                XREQ,
            ],
            "responses": detail_ops_any(),
        }
    },
}

schemas = {
    "Health": {"type": "object", "required": ["status", "cellType", "productionAuthority"],
               "properties": {"status": {"type": "string", "const": "ok"},
                              "cellType": {"type": "string",
                                           "const": "cell_type.scientific_compute"},
                              "productionAuthority": {"type": "boolean", "const": False}}},
    "Ready": {"type": "object", "required": ["status", "cellType"],
              "properties": {"status": {"type": "string", "const": "ready"},
                             "cellType": {"type": "string",
                                          "const": "cell_type.scientific_compute"}}},
    "DailyInput": {"type": "object", "required": ["tmaxMilli", "tminMilli"],
        "properties": {"tmaxMilli": {"type": "integer",
                                     "minimum": -100000, "maximum": 100000,
                                     "description": "Milli-degrees Celsius; tmax >= tmin or the day is rejected"},
                       "tminMilli": {"type": "integer",
                                     "minimum": -100000, "maximum": 100000}}},
    "SubmitJob": {"type": "object",
        "required": ["code", "method", "idempotencyKey"],
        "description": ("Thermal-time methods require baseTempMilli and daily; "
                        "scientific methods require inputs. Family dispatch is by method vocabulary."),
        "properties": {
            "code": {"type": "string"},
            "method": {"type": "string",
                       "enum": ["mcmaster-wilhelm", "corn-specific",
                                "grm-vanraden1", "gblup", "diversity", "fst", "pca",
                                "selection-rank", "ld-pair", "ld-matrix", "align-global", "align-local",
                                "motif-scan", "reml-ai", "blup-mme", "pedigree-relationship"]},
            "baseTempMilli": {"type": "integer",
                              "minimum": -50000, "maximum": 50000,
                              "description": "Base temperature in milli-degrees Celsius (thermal-time methods only)"},
            "upperCapMilli": {"type": "integer",
                              "minimum": -100000, "maximum": 100000,
                              "description": "McMaster-Wilhelm only; rejected for corn-specific"},
            "daily": {"type": "array", "minItems": 1, "maxItems": 366,
                      "items": {"$ref": "#/components/schemas/DailyInput"},
                      "description": "Thermal-time methods only"},
            "inputs": {"type": "object",
                       "description": ("Scientific methods only: validated method inputs as raw JSON; "
                                       "must carry kind equal to method (see ScientificJob method vocabulary)")},
            "sourceRefs": {"type": "array", "maxItems": 16,
                           "items": {"type": "string", "format": "uuid"},
                           "description": "Opaque public ids of accepted source facts; stored, never resolved"},
            "assumptions": {"type": "string",
                            "description": "Caller assumptions; the kernel default text is stored when absent"},
            "idempotencyKey": {"type": "string"},
            "publicId": {"type": "string", "format": "uuid"}}},
    "Job": {"type": "object",
        "required": ["publicId", "code", "method", "kernelVersion", "baseTempMilli",
                     "daily", "sourceRefs", "assumptions", "totalGddMilli", "daysTotal",
                     "daysPositive", "inputsDigest", "replayed"],
        "properties": {
            "publicId": {"type": "string", "format": "uuid"},
            "code": {"type": "string"},
            "method": {"type": "string",
                       "enum": ["mcmaster-wilhelm", "corn-specific"]},
            "kernelVersion": {"type": "string", "const": "thermal-time-gdd-1"},
            "baseTempMilli": {"type": "integer"},
            "upperCapMilli": {"type": "integer"},
            "daily": {"type": "array",
                      "items": {"$ref": "#/components/schemas/DailyInput"}},
            "sourceRefs": {"type": "array", "items": {"type": "string", "format": "uuid"}},
            "assumptions": {"type": "string"},
            "totalGddMilli": {"type": "integer", "minimum": 0},
            "daysTotal": {"type": "integer", "minimum": 1},
            "daysPositive": {"type": "integer", "minimum": 0},
            "uncertaintyMilli": {"type": ["integer", "null"],
                                 "description": "Null means deterministic-exact"},
            "inputsDigest": {"type": "string",
                             "description": "SHA-256 over the canonical input encoding"},
            "replayed": {"type": "boolean"}}},
    "JobList": {"type": "object", "required": ["data", "pagination"],
        "properties": {"data": {"type": "array", "items": {"oneOf": [REF("Job"), REF("ScientificJob")]}},
                       "pagination": REF("Pagination")}},
    "ScientificJob": {"type": "object",
        "required": ["publicId", "code", "method", "kernelVersion", "inputsDigest",
                     "inputs", "result", "sourceRefs", "assumptions", "tolerance", "replayed"],
        "properties": {
            "publicId": {"type": "string", "format": "uuid"},
            "code": {"type": "string"},
            "method": {"type": "string",
                       "enum": ["grm-vanraden1", "gblup", "diversity", "fst", "pca",
                                "selection-rank", "ld-pair", "ld-matrix", "align-global", "align-local",
                                "motif-scan", "reml-ai", "blup-mme", "pedigree-relationship"]},
            "kernelVersion": {"type": "string",
                              "enum": ["kinship-1", "blup-1", "diversity-1", "pca-1",
                                       "trait-stats-1", "ld-1", "sequence-1", "reml-1", "pedigree-1"]},
            "inputsDigest": {"type": "string",
                             "description": "SHA-256 over method, kernel version, and canonical inputs"},
            "inputs": {"type": "object",
                       "description": "Canonical validated method inputs (kind equals method)"},
            "result": {"type": "object",
                       "description": "Kernel output; verifies within the tolerance band, not bit-for-bit"},
            "sourceRefs": {"type": "array", "items": {"type": "string", "format": "uuid"}},
            "assumptions": {"type": "string"},
            "tolerance": {"type": "string",
                          "description": "Verify band for float results, e.g. rel 1e-9 abs 1e-12"},
            "replayed": {"type": "boolean"}}},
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
        "title": "BijMantra Scientific-Compute Cell - Public API",
        "version": "v1",
        "description": (
            "Frozen public contract of the scientific-compute cell "
            "(cell_type.scientific_compute). Two job families share the "
            "registry routes. Thermal-time jobs run the pure-integer "
            "fixed-point kernel thermal-time-gdd-1 at registration: the stored "
            "result always equals a fresh kernel run over the stored inputs — "
            "bit-for-bit, no tolerance band, no floats anywhere. Scientific "
            "jobs (grm-vanraden1, gblup, diversity, fst, pca, selection-rank, "
            "ld-pair, ld-matrix, align-global, align-local, motif-scan, reml-ai, blup-mme) run versioned "
            "float kernels whose stored results verify within the documented "
            "tolerance band. Source "
            "refs are stored opaque and never resolved. Shapes are cell-owned; "
            "BrAPI remains an adapter over cell contracts. No update/delete in this "
            "slice; the registry is append-only. Denials are stable codes; clients "
            "must not parse the message text. Every response carries an x-request-id "
            "header (echoed when the client sends a safe value, otherwise server-minted)."
        ),
    },
    "servers": [{"url": "http://localhost:8086", "description": "local compute gateway"}],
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

with open("boundary-compute/openapi/compute-v1.json", "w") as f:
    json.dump(doc, f, indent=2)
    f.write("\n")
print("wrote", len(json.dumps(doc)), "bytes;", len(paths), "paths")
