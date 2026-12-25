# AuMaatiKaaya Agent Guide — Rust Modular Monorepo and React/TypeScript Frontend

## Identity and scope

BijMantra is the product. AuMaatiKaaya is the internal development stream. Its directory is `aumaatikaaya/`.

**AuMaatiKaaya is the modular-monorepo architecture workspace.** It contains:
- `aum-backend/`: a Rust workspace organised around cohesive capabilities and the Vegas Principle.
- `aum-frontend/`: a React/TypeScript prototype using Bun.
- `../Ambika/ideal-module-catalog/`: the canonical module taxonomy and ownership model used to guide capability structure.
- Planning, audit, characterization, and research documents relevant to this architecture.

AuMaatiKaaya is distinct from the cell/shard reference architecture and the original Python/React prototype. Do not call AuMaatiKaaya's own infrastructure crates “the cellular platform” and do not confuse `aum-backend/hrleem/` with `Bijmantra-Cellular/cell-shard-backend/`.

## Active production-track authority (mandatory)

The accepted repository-level decision is `../bijmantraOrg/.ai/decisions/ADR-008-aumati-kaya-production-track-and-vegas-principle.md` (2026-10-24).

- `aumaatikaaya/aum-backend/` is the active production-track backend and the destination for new backend implementation work.
- `Bijmantra-Cellular/cell-shard-backend/` is a retained reference implementation and comparative evidence base, not the default production destination.
- The Vegas Principle applies to AuMaatiKaaya's modular monolith. Do not import cell/shard deployment assumptions as requirements.
- ADR-008 selects the direction; it does **not** declare the backend production-ready.
- The 2026-10-22 `DEVELOPMENT-PLAN.md` recommendation that AuMaatiKaaya remain reference-only predates ADR-008 and is superseded on production-track choice. Its compatible baseline-repair, integrity, and one-slice-at-a-time recommendations remain useful.

Do not ask the operator to choose between AuMaatiKaaya and the cellular reference on every task. Reopen that decision only if a newer explicit operator instruction or accepted architecture decision changes it.

## Architecture boundaries

- Treat this workspace as a capability-first modular monorepo, not as a cell/shard system.
- A module is a cohesive responsibility and ownership unit, not automatically a Rust crate, service, endpoint, database, or deployment.
- A capability pack is the domain ownership boundary. Domain groups are catalog navigation, not runtime boundaries.
- Every business capability has one obvious implementation home. Private implementation details must not be imported directly by unrelated capabilities.
- Cross-capability interactions use explicit, documented contracts. Wiring and composition connect capabilities; they do not own business logic.
- Keep business rules in their owning capability. Shared/infrastructure crates stay genuinely cross-cutting and domain-neutral.
- No automatic one-module-to-one-crate, one-endpoint-to-one-module, or one-table-to-one-module policy.
- Avoid introducing plugins, event buses, service meshes, or other infrastructure without a concrete requirement and evidence.
- Existing documentation may describe different historic architecture choices. Do not treat all plans as jointly authoritative. Identify the document's status and date, inspect current code, and surface conflicts instead of silently blending them.

## Backend: Rust

Backend root: `aum-backend/`. Inspect `Cargo.toml`, `README.md`, local crate manifests, tests, and build scripts before changing code.

Workspace commands documented in the backend README/build plan:

```bash
cd aum-backend
cargo build --workspace
cargo test --workspace
cargo clippy --workspace
./target/debug/check-boundaries
```

Use `cargo fmt --check` when formatting is relevant. Run database-backed tests only after confirming their test configuration and database target; do not point destructive tests at user data. Report separately which checks actually ran.

### Rust capability rules

- Keep public contracts in the designated contracts crate or the owning capability's documented public interface.
- Prefer explicit errors and clear ownership over hidden registries or ambient global state.
- Ensure REST and BrAPI mounts for the same data domain share the same store and contract boundary where intended; add regression coverage when changing wiring.
- Preserve persistence semantics: database mode must not silently fall back to an in-memory store for authoritative data.
- Authentication and authorization must be enforced by the backend. Do not weaken security to make tests pass; update test setup to supply appropriate identity and permissions.
- Treat migrations and schema changes as compatibility-sensitive: inspect migration history, consumers, and rollback implications before editing.
- Keep tenant, organization, role, policy, and data-scope enforcement at runtime boundaries.
- When changing how shared records are accessed, audited, or versioned, apply the project skill on [operational traceability and accountability](../bijmantraOrg/.ai/skills/bijmantra-scientific-traceability.md#operational-traceability-and-accountability).
- Do not use mock data or demo fallbacks in code intended for production promotion.

## Frontend: React and TypeScript

Frontend root: `aum-frontend/`. Use Bun, not npm, pnpm, or Yarn.

```bash
cd aum-frontend
bun install
bun run typecheck
bun run lint
bun run test:run
bun run build
```

For end-to-end tests, inspect the README and scripts first; browser tooling may require separate installation.

- Keep API access behind typed clients and clear capability boundaries. Do not scatter endpoint details across pages.
- Maintain one canonical owner and route/registration path for each UI behavior.
- Preserve route paths, query parameters, exports, permission checks, and persisted identity contracts during refactors unless the accepted task explicitly changes them.
- Navigation hiding is not authorization. The backend remains the security enforcement boundary.
- Do not assume current FastAPI or Rust bindings prove the destination backend design.
- When changing routing or user journeys, verify actual route/browser behavior where possible, not just compilation.
- Keep frontend and backend implementations separate, with module identity cross-referenced through the catalog when appropriate.

## Catalog use

Use `../Ambika/ideal-module-catalog/README.md` for the canonical taxonomy and follow `../Ambika/AGENTS.md` for changes to it. Its records describe the target state. Implementation requires a scoped AuMaatiKaaya decision and evidence. Preserve canonical IDs, names, classifications, pack membership, and directory slugs.

## Reading project notes safely

- `DEVELOPMENT-PLAN.md`, `PENDING-VERTICAL-SLICES.md`, `FAULTS-AND-SOLUTIONS.md`, and audits are planning or evidence documents, not automatically binding decisions.
- Specifically, the strategy section of `DEVELOPMENT-PLAN.md` is historical and superseded by ADR-008. Continue to use its technical fault inventory only where it agrees with current code and the active production-track decision.
- A plan may contain stale root paths or historical conclusions. Verify paths against the current checkout and prioritize current code, accepted decisions applicable to this architecture, and explicit operator instructions.
- When a document's recommendation conflicts with a newer architecture identity, do not replicate the conflict into code or new guidance. State the conflict and ground any decision in current operator intent and applicable accepted decisions.
- Use exact sibling paths in references: `../Ambika/`, `../Bijmantra-Cellular/`, and `../bijmantraOrg/`. Do not use ambiguous shorthand such as “platform folder.”

## Engineering workflow and closure

Project-specific Codex skills live in [`.agents/skills/`](.agents/skills/). Use the [skills guide](docs/engineering-skills.md) to choose the skill that fits the task. Work that spans layers or changes an end-to-end workflow starts with [aum-deliver-slice](.agents/skills/aum-deliver-slice/SKILL.md). For narrower tasks, open the relevant skill directly.

For a mapped capability or page, consult the [Module Assurance Registry](module-assurance/README.md) before changing it. Retrieve scoped records with `bun run assurance show` or `bun run assurance affected` from `aum-frontend/`. Record new executions and preserve prior evidence when the change affects a registered scope.

1. State the desired observable outcome and acceptance criteria.
2. Inspect ownership, public contracts, consumers, runtime wiring, tests, and configuration.
3. Implement one bounded capability slice at a time.
4. Verify the behavior with relevant tests and checks; distinguish unit, integration, database-backed, browser, and scientific validation.
5. Update only documentation made inaccurate by the change; avoid duplicate status documents and open-ended plan accumulation.
6. Preserve unrelated changes and never use destructive Git recovery without explicit approval.
7. Report files changed, commands actually executed, results, known gaps, and any decision needed. Never infer completion from file or route counts.
