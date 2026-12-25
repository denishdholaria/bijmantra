---
name: aum-postgres-security
description: Change or review AuMaatiKaaya PostgreSQL persistence, migrations, tenant access, authorization, audit history, or database runtime roles. Verify data integrity and the actual enforcement boundary.
---

# Protect and persist AuMaatiKaaya data

Trace the normal request through [gateway authentication](../../../aum-backend/hrleem/aum-gateway/src/routes.rs), active membership, capability-specific authorization, and the owning storage transaction. Derive identity, tenant and actor authority from the authenticated context. Check permissions for the action and resolve resource relationships inside that scope. OIDC and local development resolve identity differently, and a missing membership must fail closed. Preserve permitted same-organization collaboration while preventing disclosure and writes across tenant boundaries.

## Tenant data and integrity

- Check every affected path, including list, detail, mutation, export, alternate mounts and background work where relevant. Keep tenant predicates and row-level security aligned. Reuse the capability's transaction-local tenant context on the same PostgreSQL connection, such as `set_config('app.current_tenant', …, true)` in [phenotyping](../../../aum-backend/capabilities/aum-phenotyping/src/pg.rs). Verify the actual runtime role can neither bypass row-level security nor inherit privileges outside its intended scope.
- Use database constraints for durable invariants, including tenant-scoped relationships and uniqueness when applicable. Design the transaction and locking strategy around failures, stale input, concurrency and request replay. Publish success after commit. Preserve stable identifiers and add indexes justified by the access path.
- For create, read, change, delete and export accountability, apply [the project's operational traceability guidance](../../../../bijmantraOrg/.ai/skills/bijmantra-scientific-traceability.md#operational-traceability-and-accountability). Allow authorized colleagues to work with shared records and preserve relevant actor, time, action, record, revision and reason. Commit material mutations with their history. Check append-only privileges, including grants inherited through defaults. Substantiate tamper-evidence claims with a verification mechanism and a stated threat model.

## Migrations, operations, and tests

- Use the owning store's migration sequence and wire it into the configured runtime. Check fresh setup and upgrade from representative data, backfill from verified authority, and verify privileges after DDL. Consult [migration and runtime checks](references/migrations-and-runtime.md) for test setup, rollout and recovery.
- Verify with a restricted runtime role on isolated PostgreSQL. Include permitted use, missing access, a second organization, relevant absent-context behavior, and failed writes or retries. For a shared workflow, include a separate authorized colleague in the same organization. Use the effective API or worker identity for the corresponding assertion. Report the fixture scope, what exercised real PostgreSQL, and which legacy or deployment paths still need evidence.
