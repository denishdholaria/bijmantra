---
name: aum-rust-backend
description: Implement, refactor, or review an AuMaatiKaaya Rust capability, store interface, Axum handler, runtime wiring, or published API contract. Use for REST, BrAPI, and GenX backend work.
---

# Engineer the AuMaatiKaaya Rust backend

Start with the owning crate under `aum-backend/capabilities/` or the domain-neutral service under `aum-backend/hrleem/`. Inspect the [workspace manifest](../../../aum-backend/Cargo.toml), adjacent store interface and tests, and both the production-relevant and test wiring in [aum-wiring](../../../aum-backend/hrleem/aum-wiring/src/lib.rs) where applicable. Use [aum-preserve-architecture](../aum-preserve-architecture/SKILL.md) when ownership is disputed or moving.

## Maintain one implementation path

- Put invariants, validation, and operation semantics in the capability. Use its existing typed inputs, domain errors, and public store interface. Place reusable contracts in the owning public module or `aum-contracts` according to existing consumers. Introduce a new trait when a genuine adapter or public boundary needs it. Use the workspace's shared dependency and lint configuration.
- Resolve `AuthenticatedUser` and transport types at the Axum boundary. Enforce the required membership, action permission, and business scope there or through the existing application service. Preserve the capability's error mapping and keep database internals out of public errors. A typed `Uuid` is a record key and requires a separate ownership check. Follow [ADR-006](../../../../bijmantraOrg/.ai/decisions/ADR-006-uuidv7-default-identity.md) for new internal IDs and retain established external identifiers.
- Reuse the relevant `Pg*Store` and its contract for durable work. Follow [aum-postgres-security](../aum-postgres-security/SKILL.md) for transactions and schema changes. If the capability has an in-memory adapter for tests, keep its contract behavior congruent and exercise PostgreSQL for guarantees that depend on SQL, roles, or concurrency.
- Add only the composition needed to make the normal runtime path work. Reuse existing stores and share their `Arc` handles for the same data owner across routers and Reevu tools. Keep migrations and worker lifecycle connected to the intended runtime mode. Inspect [ADR-009](../../../../bijmantraOrg/.ai/decisions/ADR-009-reevu-data-ownership-and-staged-database-strategy.md) when exposing capability data through Reevu.

## Errors, async work, and verification

- Borrow for local operations and take ownership where a request, task, or persistence boundary requires it. Reuse `ContractError` or the capability error type and propagate failures with context. Reserve panics for startup invariants and test assertions. Use prepared parameter binding and bounded queries. Keep lock and pool usage short, release synchronous guards before asynchronous I/O, and define cancellation and retry behavior where the operation can outlive the request.
- Move blocking or compute-heavy work off request-path async execution using the established worker or compute boundary when warranted. Preserve method identity and scientific provenance using the [shared traceability guidance](../../../../bijmantraOrg/.ai/skills/bijmantra-scientific-traceability.md) when computation changes meaning. Instrument failures with useful operation and correlation context while protecting secrets and sensitive data.
- Apply the [contract reference](references/contracts.md) for API, interoperability, export, or generated binding changes and for refactors that could affect public consumers. Run focused crate and wiring tests with the relevant features. Use workspace compilation, formatting and Clippy when scope warrants them, and inspect Cargo dependency changes directly for ownership. The [backend README](../../../aum-backend/README.md) lists standard checks.
