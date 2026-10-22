#!/usr/bin/env python3
"""Generate the frozen phenotype OpenAPI 3.1 contract (deterministic)."""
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


def make_entity(prefix, singular, create_schema, view_schema, list_schema,
                 extra_list_params=()):
    base = f"/api/v2/phenotype/{prefix}"
    params = [
        {"name": "search", "in": "query", "required": False,
         "schema": {"type": "string"},
         "description": "Literal prefix match on code or name."},
        *extra_list_params,
        {"name": "page", "in": "query", "required": False,
         "schema": {"type": "integer", "minimum": 1, "default": 1}},
        {"name": "pageSize", "in": "query", "required": False,
         "schema": {"type": "integer", "minimum": 1, "maximum": 200, "default": 50},
         "description": "Larger requests are clamped to 200."},
        XREQ,
    ]
    err = lambda c: {"$ref": "#/components/responses/Error"}
    return {
        base: {
            "get": {
                "summary": f"Tenant-scoped, paginated {singular} registry in byte/codepoint order",
                "parameters": params,
                "responses": {
                    "200": {"description": "Byte-ordered page under the given filter",
                            "content": {"application/json": {"schema": REF(list_schema)}}},
                    "401": err(401), "403": err(403), "503": err(503),
                },
            },
            "post": {
                "summary": f"Register one {singular} idempotently",
                "parameters": [XREQ],
                "requestBody": {"required": True, "content": {
                    "application/json": {"schema": REF(create_schema)}}},
                "responses": {
                    "200": {"description": (
                        f"{singular} registered (replayed=false) or an identical earlier "
                        "registration replayed (replayed=true)"),
                        "content": {"application/json": {"schema": REF(view_schema)}}},
                    "401": err(401), "403": err(403), "409": err(409),
                    "413": err(413), "422": err(422), "429": err(429), "503": err(503),
                },
            },
        },
        base + "/by-code/{code}": {
            "get": {
                "summary": f"One {singular} by curator-assigned code within the tenant's scope",
                "parameters": [
                    {"name": "code", "in": "path", "required": True,
                     "schema": {"type": "string"}},
                    XREQ,
                ],
                "responses": detail_ops(view_schema),
            }
        },
        base + "/{publicId}": {
            "get": {
                "summary": f"One {singular} by public id within the tenant's scope",
                "parameters": [
                    {"name": "publicId", "in": "path", "required": True,
                     "schema": {"type": "string", "format": "uuid"}},
                    XREQ,
                ],
                "responses": detail_ops(view_schema),
            }
        },
    }


paths = {
    "/health": {"get": {"summary": "Liveness probe for the phenotype boundary",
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
}
units_extra = (
    {"name": "studyRef", "in": "query", "required": False,
     "schema": {"type": "string", "format": "uuid"},
     "description": "Exact study-ref match on the stored opaque ref; never resolved. Units without a study ref never match."},
)
paths.update(make_entity("units", "observation unit", "CreateUnit", "Unit", "UnitList", units_extra))
obs_extra = (
    {"name": "unitCode", "in": "query", "required": False,
     "schema": {"type": "string"},
     "description": "Exact unit code filter; resolved in-tenant, never expanded."},
    {"name": "variableRef", "in": "query", "required": False,
     "schema": {"type": "string", "format": "uuid"},
     "description": "Exact variable-ref match on the stored opaque ref; never resolved."},
)
paths.update(make_entity("observations", "observation", "CreateObservation",
                          "Observation", "ObservationList", obs_extra))


def view_props(extra):
    base = {"publicId": {"type": "string", "format": "uuid"},
            "code": {"type": "string"},
            "replayed": {"type": "boolean"}}
    base.update(extra)
    return base


def list_of(view):
    return {"type": "object", "required": ["data", "pagination"],
            "properties": {"data": {"type": "array", "items": REF(view)},
                           "pagination": REF("Pagination")}}


schemas = {
    "Health": {"type": "object", "required": ["status", "cellType", "productionAuthority"],
               "properties": {"status": {"type": "string", "const": "ok"},
                              "cellType": {"type": "string",
                                           "const": "cell_type.phenotype_observation"},
                              "productionAuthority": {"type": "boolean", "const": False}}},
    "Ready": {"type": "object", "required": ["status", "cellType"],
              "properties": {"status": {"type": "string", "const": "ready"},
                             "cellType": {"type": "string",
                                          "const": "cell_type.phenotype_observation"}}},
    "CreateUnit": {"type": "object", "required": ["code", "name", "idempotencyKey"],
        "properties": {"code": {"type": "string"}, "name": {"type": "string"},
                       "level": {"type": "string", "description": "Free text: plot/plant/row..."},
                       "germplasmRef": {"type": "string", "format": "uuid",
                                        "description": "Opaque public id of another cell's record; stored, never resolved"},
                       "studyRef": {"type": "string", "format": "uuid",
                                    "description": "Opaque public id of another cell's record; stored, never resolved"},
                       "idempotencyKey": {"type": "string"},
                       "publicId": {"type": "string", "format": "uuid"}}},
    "Unit": {"type": "object",
        "required": ["publicId", "code", "name", "replayed"],
        "properties": view_props({"name": {"type": "string"},
                                  "level": {"type": "string"},
                                  "germplasmRef": {"type": "string", "format": "uuid"},
                                  "studyRef": {"type": "string", "format": "uuid"}})},
    "UnitList": list_of("Unit"),
    "CreateObservation": {"type": "object",
        "required": ["code", "variableRef", "unitRef", "value", "idempotencyKey"],
        "properties": {"code": {"type": "string"},
                       "variableRef": {"type": "string", "format": "uuid",
                                       "description": "Ontology variable public id; stored opaque, never resolved"},
                       "unitRef": {"type": "string", "format": "uuid",
                                   "description": "In-tenant unit public id; existence is checked, never joined"},
                       "value": {"type": "string", "maxLength": 1000,
                                 "description": "One recorded datum as text; never parsed by the cell"},
                       "observedAt": {"type": "string",
                                      "description": "RFC3339 timestamp, preserved byte-identical"},
                       "idempotencyKey": {"type": "string"},
                       "publicId": {"type": "string", "format": "uuid"}}},
    "Observation": {"type": "object",
        "required": ["publicId", "code", "variableRef", "unitRef", "value", "replayed"],
        "properties": view_props({
            "variableRef": {"type": "string", "format": "uuid"},
            "unitRef": {"type": "string", "format": "uuid"},
            "value": {"type": "string"},
            "observedAt": {"type": "string"}})},
    "ObservationList": list_of("Observation"),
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
        "title": "BijMantra Phenotype Observation Cell - Public API",
        "version": "v1",
        "description": (
            "Frozen public contract of the phenotype observation cell "
            "(cell_type.phenotype_observation). Observation units and observation "
            "values, each with a curator-assigned code unique per tenant per kind. "
            "An observation's unit ref must exist in-tenant; variable, germplasm, "
            "and study refs are stored opaque and never resolved — cross-cell reads "
            "are forbidden in the critical write path. Values are stored and returned "
            "byte-identical, never parsed; timestamps are validated as strict RFC3339 "
            "and preserved byte-identical. Shapes are cell-owned, not BrAPI-shaped; "
            "BrAPI remains an adapter over cell contracts. No update/delete in this "
            "slice; the registry is append-only. Denials are stable codes; clients "
            "must not parse the message text. Every response carries an x-request-id "
            "header (echoed when the client sends a safe value, otherwise server-minted)."
        ),
    },
    "servers": [{"url": "http://localhost:8085", "description": "local phenotype gateway"}],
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

with open("boundary-phenotype/openapi/phenotype-v1.json", "w") as f:
    json.dump(doc, f, indent=2)
    f.write("\n")
print("wrote", len(json.dumps(doc)), "bytes;", len(paths), "paths")
