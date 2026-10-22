#!/usr/bin/env python3
"""Generate the frozen breeding OpenAPI 3.1 contract (deterministic)."""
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
    base = f"/api/v2/breeding/{prefix}"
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
    "/health": {"get": {"summary": "Liveness probe for the breeding boundary",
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
paths.update(make_entity("projects", "crossing project",
                          "CreateProject", "Project", "ProjectList"))
paths.update(make_entity("planned-crosses", "planned cross",
                          "CreatePlannedCross", "PlannedCross", "PlannedCrossList"))
cross_extra = (
    {"name": "projectCode", "in": "query", "required": False,
     "schema": {"type": "string"},
     "description": "Exact project code filter; resolved in-tenant, never expanded."},
)
paths.update(make_entity("crosses", "cross",
                          "CreateCross", "Cross", "CrossList", cross_extra))
selection_extra = (
    {"name": "subjectRef", "in": "query", "required": False,
     "schema": {"type": "string", "format": "uuid"},
     "description": "Exact opaque subject match on the stored subjectRef string; never resolved, never expanded."},
)
paths.update(make_entity("selections", "selection decision",
                          "CreateSelection", "Selection", "SelectionList", selection_extra))

uuid_list = lambda desc: {"type": "array", "minItems": 1, "maxItems": 200,  # noqa: E731
                          "items": {"type": "string", "format": "uuid"},
                          "description": desc}

paths["/api/v2/breeding/progeny"] = {
    "post": {
        "summary": "Register one offspring-to-actual-cross association idempotently",
        "parameters": [XREQ],
        "requestBody": {"required": True, "content": {
            "application/json": {"schema": REF("CreateProgeny")}}},
        "responses": {
            "200": {"description": (
                "Progeny registered (replayed=false) or an identical earlier "
                "registration replayed (replayed=true)"),
                "content": {"application/json": {"schema": REF("Progeny")}}},
            "401": {"$ref": "#/components/responses/Error"},
            "403": {"$ref": "#/components/responses/Error"},
            "409": {"$ref": "#/components/responses/Error"},
            "413": {"$ref": "#/components/responses/Error"},
            "422": {"$ref": "#/components/responses/Error"},
            "429": {"$ref": "#/components/responses/Error"},
            "503": {"$ref": "#/components/responses/Error"},
        },
    },
}
paths["/api/v2/breeding/pedigree-lineage"] = {
    "post": {
        "summary": ("Resolve pedigree lineage with full ancestor closure for an analysis "
                    "population from owned cross records (domain read, no storage, no mathematics)"),
        "parameters": [XREQ],
        "requestBody": {"required": True, "content": {
            "application/json": {"schema": REF("ResolveLineage")}}},
        "responses": {
            "200": {"description": (
                "Canonical triples in topological order (parents before offspring), "
                "expanded to the full ancestor closure (bounded: 200 total individuals, "
                "32 generations); NO_PEDIGREE_AVAILABLE is a valid empty state, never an error"),
                "content": {"application/json": {"schema": REF("LineageResolution")}}},
            "401": {"$ref": "#/components/responses/Error"},
            "403": {"$ref": "#/components/responses/Error"},
            "413": {"$ref": "#/components/responses/Error"},
            "422": {"$ref": "#/components/responses/Error"},
            "503": {"$ref": "#/components/responses/Error"},
        },
    },
}


def view_props(extra):
    base = {"publicId": {"type": "string", "format": "uuid"},
            "code": {"type": "string"},
            "name": {"type": "string"},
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
                                           "const": "cell_type.breeding_record"},
                              "productionAuthority": {"type": "boolean", "const": False}}},
    "Ready": {"type": "object", "required": ["status", "cellType"],
              "properties": {"status": {"type": "string", "const": "ready"},
                             "cellType": {"type": "string",
                                          "const": "cell_type.breeding_record"}}},
    "CreateProject": {"type": "object", "required": ["code", "name", "idempotencyKey"],
        "properties": {"code": {"type": "string"}, "name": {"type": "string"},
                       "description": {"type": "string"},
                       "crossingYear": {"type": "integer", "minimum": 1900, "maximum": 2100},
                       "idempotencyKey": {"type": "string"},
                       "publicId": {"type": "string", "format": "uuid"}}},
    "Project": {"type": "object",
        "required": ["publicId", "code", "name", "replayed"],
        "properties": view_props({"description": {"type": "string"},
                                  "crossingYear": {"type": "integer",
                                                   "minimum": 1900, "maximum": 2100}})},
    "ProjectList": list_of("Project"),
    "CreatePlannedCross": {"type": "object",
        "required": ["code", "name", "projectRef", "femaleParent", "maleParent",
                     "idempotencyKey"],
        "properties": {"code": {"type": "string"}, "name": {"type": "string"},
                       "projectRef": {"type": "string", "format": "uuid",
                                      "description": "In-tenant project public id; existence is checked, never joined"},
                       "femaleParent": {"type": "string", "format": "uuid",
                                        "description": "Opaque public id of another cell's record; stored, never resolved"},
                       "maleParent": {"type": "string", "format": "uuid",
                                      "description": "Opaque public id of another cell's record; stored, never resolved"},
                       "crossingMethod": {"type": "string"},
                       "idempotencyKey": {"type": "string"},
                       "publicId": {"type": "string", "format": "uuid"}}},
    "PlannedCross": {"type": "object",
        "required": ["publicId", "code", "name", "projectRef",
                     "femaleParent", "maleParent", "replayed"],
        "properties": view_props({
            "projectRef": {"type": "string", "format": "uuid"},
            "femaleParent": {"type": "string", "format": "uuid"},
            "maleParent": {"type": "string", "format": "uuid"},
            "crossingMethod": {"type": "string"}})},
    "PlannedCrossList": list_of("PlannedCross"),
    "CreateCross": {"type": "object",
        "required": ["code", "name", "projectRef", "femaleParent", "maleParent",
                     "idempotencyKey"],
        "properties": {"code": {"type": "string"}, "name": {"type": "string"},
                       "projectRef": {"type": "string", "format": "uuid",
                                      "description": "In-tenant project public id; existence is checked, never joined"},
                       "plannedCrossRef": {"type": "string", "format": "uuid",
                                           "description": "Optional execution link to an in-tenant planned cross; existence is checked when present"},
                       "femaleParent": {"type": "string", "format": "uuid",
                                        "description": "Opaque public id of another cell's record; stored, never resolved"},
                       "maleParent": {"type": "string", "format": "uuid",
                                      "description": "Opaque public id of another cell's record; stored, never resolved"},
                       "crossType": {"type": "string"},
                       "generation": {"type": "string"},
                       "idempotencyKey": {"type": "string"},
                       "publicId": {"type": "string", "format": "uuid"}}},
    "Cross": {"type": "object",
        "required": ["publicId", "code", "name", "projectRef",
                     "femaleParent", "maleParent", "replayed"],
        "properties": view_props({
            "projectRef": {"type": "string", "format": "uuid"},
            "plannedCrossRef": {"type": "string", "format": "uuid"},
            "femaleParent": {"type": "string", "format": "uuid"},
            "maleParent": {"type": "string", "format": "uuid"},
            "crossType": {"type": "string"},
            "generation": {"type": "string"}})},
    "CrossList": list_of("Cross"),
    "CreateSelection": {"type": "object",
        "required": ["code", "name", "subjectRef", "decision", "idempotencyKey"],
        "properties": {"code": {"type": "string"}, "name": {"type": "string"},
                       "subjectRef": {"type": "string", "format": "uuid",
                                      "description": "Opaque public id of another cell's record; stored, never resolved"},
                       "decision": {"type": "string",
                                    "enum": ["advance", "reject", "hold", "release"]},
                       "trialRef": {"type": "string", "format": "uuid",
                                    "description": "Opaque public id of another cell's record; stored, never resolved"},
                       "notes": {"type": "string"},
                       "idempotencyKey": {"type": "string"},
                       "publicId": {"type": "string", "format": "uuid"}}},
    "Selection": {"type": "object",
        "required": ["publicId", "code", "name", "subjectRef", "decision", "replayed"],
        "properties": view_props({
            "subjectRef": {"type": "string", "format": "uuid"},
            "decision": {"type": "string",
                         "enum": ["advance", "reject", "hold", "release"]},
            "trialRef": {"type": "string", "format": "uuid"},
            "notes": {"type": "string"}})},
    "SelectionList": list_of("Selection"),
    "CreateProgeny": {"type": "object",
        "required": ["code", "name", "crossRef", "individualRef", "idempotencyKey"],
        "properties": {"code": {"type": "string"}, "name": {"type": "string"},
                       "crossRef": {"type": "string", "format": "uuid",
                                    "description": "In-tenant actual cross public id; existence is checked, never joined. Planned crosses cannot satisfy this reference."},
                       "individualRef": {"type": "string", "format": "uuid",
                                         "description": "Opaque public id of another cell's record (typically a germplasm accession); stored, never resolved"},
                       "idempotencyKey": {"type": "string"},
                       "publicId": {"type": "string", "format": "uuid"}}},
    "Progeny": {"type": "object",
        "required": ["publicId", "code", "name", "crossRef", "individualRef", "replayed"],
        "properties": view_props({
            "crossRef": {"type": "string", "format": "uuid"},
            "individualRef": {"type": "string", "format": "uuid"}})},
    "ResolveLineage": {"type": "object", "required": ["individuals"],
        "properties": {"individuals": uuid_list(
            "Analysis individual public ids (1 to 200); duplicates, malformed ids, and oversized sets fail as 422")}},
    "LineageResolution": {"type": "object",
        "required": ["status", "individuals", "sires", "dams", "crossRefs", "observed"],
        "properties": {
            "status": {"type": "string", "enum": ["AVAILABLE", "NO_PEDIGREE_AVAILABLE"],
                       "description": "AVAILABLE when at least one parent link exists in the closure; NO_PEDIGREE_AVAILABLE is a valid empty state"},
            "individuals": {"type": "array", "items": {"type": "string", "format": "uuid"},
                            "description": "Canonical topological order over the expanded ancestor closure: parents before offspring"},
            "sires": {"type": "array", "items": {"type": ["string", "null"], "format": "uuid"},
                      "description": "Sire per position (cross male_parent); null is an unknown founder"},
            "dams": {"type": "array", "items": {"type": ["string", "null"], "format": "uuid"},
                     "description": "Dam per position (cross female_parent); null is an unknown founder"},
            "crossRefs": {"type": "array", "items": {"type": ["string", "null"], "format": "uuid"},
                          "description": "Producing actual cross per position; null exactly when both parents are unknown"},
            "observed": {"type": "array", "items": {"type": "boolean"},
                         "description": "Per position: true for requested analysis individuals, false for ancestors added by expansion (no observations exist for these positions)"}}},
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
        "title": "BijMantra Breeding Record Cell - Public API",
        "version": "v1",
        "description": (
            "Frozen public contract of the breeding record cell "
            "(cell_type.breeding_record). Crossing projects, planned crosses, "
            "crosses, progeny associations, and selection decisions, each with a "
            "curator-assigned code unique per tenant per kind. Project refs, the "
            "cross execution link, and the progeny producing-cross link "
            "must exist in-tenant and are stored opaque, never joined or resolved; "
            "parent, subject, trial, and individual refs live in other cells and stay opaque by "
            "invariant. Execution of a planned cross is evidenced by a later Cross "
            "record naming it, never by a status transition. Pedigree lineage "
            "resolution is a domain read over owned cross records (canonical "
            "triples, no mathematics); relationship mathematics lives in the "
            "compute cell. Shapes are cell-owned, "
            "not BrAPI-shaped; BrAPI remains an adapter over cell contracts. No "
            "update/delete in this slice; the registry is append-only. Denials are "
            "stable codes; clients must not parse the message text. Every response "
            "carries an x-request-id header (echoed when the client sends a safe "
            "value, otherwise server-minted)."
        ),
    },
    "servers": [{"url": "http://localhost:8087", "description": "local breeding gateway"}],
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

with open("boundary-breeding/openapi/breeding-v1.json", "w") as f:
    json.dump(doc, f, indent=2)
    f.write("\n")
print("wrote", len(json.dumps(doc)), "bytes;", len(paths), "paths")
