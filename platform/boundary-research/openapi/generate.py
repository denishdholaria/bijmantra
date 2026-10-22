#!/usr/bin/env python3
"""Generate the frozen research OpenAPI 3.1 contract (deterministic)."""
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
    base = f"/api/v2/research/{prefix}"
    params = [
        {"name": "search", "in": "query", "required": False,
         "schema": {"type": "string"},
         "description": "Literal prefix match on code or title/name."},
        *extra_list_params,
        {"name": "page", "in": "query", "required": False,
         "schema": {"type": "integer", "minimum": 1, "default": 1}},
        {"name": "pageSize", "in": "query", "required": False,
         "schema": {"type": "integer", "minimum": 1, "maximum": 200, "default": 50},
         "description": "Larger requests are clamped to 200."},
        XREQ,
    ]
    err = lambda c: {"$ref": "#/components/responses/Error"}  # noqa: E731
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
    "/health": {"get": {"summary": "Liveness probe for the research boundary",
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
paths.update(make_entity("assets", "research asset",
                          "CreateAsset", "Asset", "AssetList"))
promo_extra = (
    {"name": "assetCode", "in": "query", "required": False,
     "schema": {"type": "string"},
     "description": "Exact asset code filter; resolved in-tenant, never expanded."},
)
paths.update(make_entity("promotions", "promotion decision",
                          "CreatePromotion", "Promotion", "PromotionList", promo_extra))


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
                                           "const": "cell_type.research_asset"},
                              "productionAuthority": {"type": "boolean", "const": False}}},
    "Ready": {"type": "object", "required": ["status", "cellType"],
              "properties": {"status": {"type": "string", "const": "ready"},
                             "cellType": {"type": "string",
                                          "const": "cell_type.research_asset"}}},
    "CreateAsset": {"type": "object", "required": ["code", "title", "assetKind", "idempotencyKey"],
        "properties": {"code": {"type": "string"}, "title": {"type": "string"},
                       "description": {"type": "string"},
                       "assetKind": {"type": "string",
                                     "enum": ["dataset", "api", "ai_model", "pipeline",
                                              "visualization", "notebook",
                                              "object_storage_artifact", "ontology"],
                                     "description": "Adopted federated vocabulary, exact match"},
                       "license": {"type": "string"},
                       "access": {"type": "string", "enum": ["public", "restricted"],
                                  "default": "public"},
                       "creators": {"type": "array", "maxItems": 16,
                                    "items": {"type": "string", "maxLength": 128},
                                    "description": "Opaque names; person identity belongs to the identity cell"},
                       "keywords": {"type": "array", "maxItems": 32,
                                    "items": {"type": "string", "maxLength": 64}},
                       "version": {"type": "string"},
                       "dataStandard": {"type": "string"},
                       "sourceRefs": {"type": "array", "maxItems": 16,
                                      "items": {"type": "string", "format": "uuid"},
                                      "description": "Opaque public ids of accepted source facts; stored, never resolved"},
                       "idempotencyKey": {"type": "string"},
                       "publicId": {"type": "string", "format": "uuid"}}},
    "Asset": {"type": "object",
        "required": ["publicId", "code", "title", "assetKind", "access",
                     "creators", "keywords", "sourceRefs", "replayed"],
        "properties": view_props({
            "title": {"type": "string"},
            "description": {"type": "string"},
            "assetKind": {"type": "string",
                          "enum": ["dataset", "api", "ai_model", "pipeline",
                                   "visualization", "notebook",
                                   "object_storage_artifact", "ontology"]},
            "license": {"type": "string"},
            "access": {"type": "string", "enum": ["public", "restricted"]},
            "creators": {"type": "array", "items": {"type": "string"}},
            "keywords": {"type": "array", "items": {"type": "string"}},
            "version": {"type": "string"},
            "dataStandard": {"type": "string"},
            "sourceRefs": {"type": "array", "items": {"type": "string", "format": "uuid"}}})},
    "AssetList": list_of("Asset"),
    "CreatePromotion": {"type": "object",
        "required": ["code", "name", "assetRef", "decision", "idempotencyKey"],
        "properties": {"code": {"type": "string"}, "name": {"type": "string"},
                       "assetRef": {"type": "string", "format": "uuid",
                                    "description": "In-tenant asset public id; existence is checked, never joined"},
                       "decision": {"type": "string", "enum": ["approve", "reject"]},
                       "notes": {"type": "string"},
                       "idempotencyKey": {"type": "string"},
                       "publicId": {"type": "string", "format": "uuid"}}},
    "Promotion": {"type": "object",
        "required": ["publicId", "code", "name", "assetRef", "decision", "replayed"],
        "properties": view_props({
            "name": {"type": "string"},
            "assetRef": {"type": "string", "format": "uuid"},
            "decision": {"type": "string", "enum": ["approve", "reject"]},
            "notes": {"type": "string"}})},
    "PromotionList": list_of("Promotion"),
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
        "title": "BijMantra Research Asset Cell - Public API",
        "version": "v1",
        "description": (
            "Frozen public contract of the research asset cell "
            "(cell_type.research_asset). FAIR metadata envelopes and explicit "
            "promotion decisions, each with a curator-assigned code unique per "
            "tenant per kind. A promotion's asset ref must exist in-tenant; source "
            "refs live in other cells and stay opaque by invariant. Federated scope "
            "is cross-cell within the tenant — connectors, DOI minting, and "
            "cross-institutional federation are explicitly out of this slice. Shapes "
            "are cell-owned; BrAPI remains an adapter over cell contracts. No "
            "update/delete in this slice; the registry is append-only. Denials are "
            "stable codes; clients must not parse the message text. Every response "
            "carries an x-request-id header (echoed when the client sends a safe "
            "value, otherwise server-minted)."
        ),
    },
    "servers": [{"url": "http://localhost:8088", "description": "local research gateway"}],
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

with open("boundary-research/openapi/research-v1.json", "w") as f:
    json.dump(doc, f, indent=2)
    f.write("\n")
print("wrote", len(json.dumps(doc)), "bytes;", len(paths), "paths")
