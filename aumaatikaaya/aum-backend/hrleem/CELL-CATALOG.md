# BijMantra — Backend Capability Crosswalk (Supporting Reference)

> **Status:** Supporting crosswalk, not the canonical module catalog. It maps implementation evidence and may lag behind the canonical inventory.
> **Canonical identity source:** `Ambika/ideal-module-catalog/` is authoritative for module IDs, names, classifications, pack membership, and directory slugs. `docs/architecture/proposals/IDEAL-MODULE-MODEL.md` is supporting design rationale.
> **Implementation authority:** `cell-shard-backend/` (repository root) is the reference implementation. This crosswalk is not implementation authorization.
> **Rule:** Domain groups are navigation only. Capability packs are the ownership boundary. Modules are bounded responsibilities.

## Status legend

| Status | Meaning |
|---|---|
| `current_verified` | Production-source implementation + evidence establish scoped behavior |
| `current_partial` | Owner exists but scope narrower than target module |
| `target_candidate` | Valuable domain concept, no accepted implementation scope |
| `decision_required` | More than one plausible owner or no clear source-of-truth decision |
| `deferred` | Intentionally postponed |
| `prototype_only` | Appears in legacy UI/Python/experimental trees only |
| `rejected` | Explicitly excluded with reason |

---

## Capability packs → current backend / frontend

| Ideal pack | Backend (aum-*) | Frontend (capabilities/) | Status |
|---|---|---|---|
| A1 Identity/tenancy | aum-admin (scaffold) | administration/auth | `current_partial` (token verification only; durable membership deferred) |
| A2 Authorization/policy | aum-admin | administration | `current_partial` |
| A3 Governance/audit/security | (none) | — | `target_candidate` |
| B1 Crop/species/taxonomy ref | aum-core (common crop names) | (scattered) | `current_partial` |
| B2 Program/research org records | aum-core (programs, studies, trials) | plant-breeding/* | `current_partial` |
| B3 Location & calendar ref | aum-core (locations, seasons) | field-research, administration | `current_partial` |
| C1 Germplasm passport & identity | aum-germplasm | plant-breeding/germplasm, seed-bank | `current_partial` (narrow slice) |
| D1 Seed-lot identity & quantity ledger | aum-germplasm (seed lots) | seed-operations, seed-bank | `current_partial` |
| D2 Genebank storage & conservation | (scaffold) | seed-bank | `target_candidate` |
| D3 Material/biological sample identity | aum-genotyping (SampleStore) | — | `current_partial` (owner resolved: aum-genotyping) |
| E1 Breeding records & planning | aum-breeding | plant-breeding/breeding-workflows | `current_partial` |
| F1 Trial & study administration | aum-core, aum-trials | plant-breeding/trials | `current_partial` |
| G1 Trait semantics / ontologies | aum-phenotyping (traits, methods, variables, scales) | plant-breeding/phenotyping | `current_partial` |
| H1 Phenotyping / observations | aum-phenotyping (obs units, observations, images) | plant-breeding/phenotyping | `current_partial` |
| I1 Genotyping source records | aum-genotyping | plant-breeding/genotyping | `current_partial` (owner resolved: aum-genotyping) |
| I2 Genomics / molecular data prep | aum-genomics | plant-breeding/genomic-analysis | `target_candidate` |
| J1 Scientific compute | aum-compute | (wasm-* pages) | `current_partial` (method-by-method) |
| K1 Farm/field/crop-cycle operations | aum-field | field-research/field, agronomy | `target_candidate` |
| K2 Agricultural inputs & resources | (none) | — | `target_candidate` |
| L1 Environment/weather/soil/climate | aum-environment | field-research (soil, water, environment) | `target_candidate` (no complete source-data owner) |
| M1 GIS & spatial | (none) | field-research (maps, spatial) | `target_candidate` |
| M2 Earth observation & remote sensing | (none) | field-research (plant-vision) | `target_candidate` |
| M3 IoT/sensors/field capture | (scaffold) | field-research/sensor-networks | `target_candidate` |
| N1 Crop health / IPM | (scaffold) | field-research/crop-protection | `target_candidate` |
| O1 Advisory/forecasting/decision support | aum-forecasting, aum-ai | field-research/crop-intelligence | `target_candidate` |
| P1 Variety regulation & DUS | aum-regulatory, aum-ip | commercial (DUS) | `target_candidate` |
| P2 IP & material rights | aum-ip | commercial | `target_candidate` |
| Q1/Q2 Seed production/quality/commercial | aum-inventory, aum-marketplace | seed-operations, commercial | `target_candidate` |
| R1 Marketplace/sales/customer ops | aum-marketplace | commercial | `target_candidate` |
| S1 Research assets | aum-research | knowledge | `current_partial` (narrow scope) |
| S2 Knowledge/evidence discovery | aum-collaboration, aum-reevu (retrieval) | knowledge, ai | `current_partial` |
| T1 Data intake/quality | aum-data | (scattered) | `target_candidate` |
| T2 External standards & partner exchange | (adapters in cells) | (adapters) | `target_candidate` (adapter layer, not owner) |
| T3 Offline/multi-device sync | (none) | platform/offline, platform/sync | `target_candidate` |
| U1/U2 Collaboration/tasks/workflow | aum-collaboration, aum-messaging | knowledge | `target_candidate` |
| V1 AI runtime & model access | aum-ai | ai, platform/ai-runtime | `target_candidate` |
| V2 REEVU orchestration & evidence | aum-reevu, aum-genx | ai, cell-shard-backend/ai-runtime | `current_partial` (bounded evidence only) |
| V3 Scientific model lifecycle | (none) | — | `target_candidate` |
| V4 Isolated polyglot execution | aum-sandbox | — | `current_partial` (bounded adapter) |
| W1 User-facing administration | aum-admin | administration | `current_partial` (scaffold) |
| W2 Developer platform | aum-developer, aum-monitoring | administration/developer | `target_candidate` |
| W3 Reliability/security ops/recovery | aum-monitoring, aum-sandbox | administration | `target_candidate` |
| X1–X13 Client experiences | (frontend only) | app shell, routes, pages | `current_partial` (presentation only) |

---

## Ownership markers (resolved 2026-10-20)

Decisions made per ideal model guidance (§5, §9) and existing cell fit. Each marker resolved to a single authoritative owner. Adjacent modules hold references/projections only.

| # | Concept | Authoritative owner | Adjacent (reference only) | Resolution |
|---|---|---|---|---|
| 1 | Genotyping source data (sample/assay/variant datasets) | `aum-genotyping` (SampleStore, VariantSetStore, CallSetStore, VariantStore, CallStore) | `aum-genomics`, `aum-compute` (derived analysis) | Genotyping owns raw/call/variant facts; compute owns derived results |
| 2 | Sample identity & vendor lab workflows | `aum-genotyping` (SampleStore, VendorSampleStore, PlateStore) | `aum-germplasm` (accession ref) | Sample registration lives in genotyping; accession is a reference |
| 3 | Environment/sensing (weather, soil, sensors, GIS) | `aum-environment` (StationStore) + new `aum-sensing` pack (target) | `aum-field` (field ops), `aum-compute` (models) | Environment owns observed facts; GIS is a spatial adapter, not a separate owner |
| 4 | DUS / variety registration / regulatory evidence | `aum-regulatory` (DusTestStore) | `aum-trials` (trial evidence), `aum-ip` (legal rights), `aum-phenotyping` (traits) | Regulatory owns DUS trial/assessment evidence; IP owns legal rights |
| 5 | IP, MTA/SMTA, legal title | `aum-ip` (LicenseStore) | `aum-regulatory` (evidence), `aum-germplasm` (accession custody) | IP owns license terms/restrictions; physical custody stays in seedlot |
| 6 | Commercial seed production & warehouse inventory | `aum-inventory` (ItemStore) + `aum-marketplace` (OrderStore) | `aum-germplasm` (source lot ref) | Inventory owns warehouse stock; marketplace owns orders/catalog; conservation lots are NOT sellable SKUs |
| 7 | Import/export, data quality, offline sync | Owner-specific adapters + `aum-data` (RecordStore) for staging/validation | Each source cell owns its import logic | No general data-stewardship owner; adapters write through source-owner contracts |
| 8 | Identity, organization membership, role lifecycle | `aum-admin` (UserStore) | All cells (reference actor identity) | Admin owns users/roles/memberships; token verification is auth, not membership management |
| 9 | Image source vs image-derived score | `aum-phenotyping` (PImageStore) owns source image metadata; `aum-compute` owns derived scores | `aum-ai` (model provenance) | Raw image evidence is never overwritten by model output |
| 10 | Genotype source data vs genomic analysis | `aum-genotyping` owns raw/calls/variants; `aum-genomics` + `aum-compute` own derived analysis | `aum-breeding` (consumes genotype refs) | Compute consumes bounded, versioned input references |
| 11 | Source environment data vs forecasts | `aum-environment` owns observed facts; `aum-forecasting` + `aum-compute` own reproducible model execution; `aum-ai` owns advisory decision record | `aum-field` (field ops) | Forecast is a prediction, not an observed fact; advisory references input versions + uncertainty |
| 12 | Trial/study design vs observation vs analysis | `aum-trials`/`aum-core` own design facts; `aum-phenotyping` owns raw observations; `aum-compute` owns derived results | `aum-breeding` (consumes trial evidence) | Compute must not silently update trial facts; trial must not become analysis-result store |

### Consequence

All 12 markers are now resolved. No `decision_required` items remain in the catalog. Proceed to vertical slice selection.


## Canonical naming rules (from ideal model §3)

- Domain group: human-readable title (navigation only).
- Capability pack: stable dotted name (e.g., `germplasm.passport`).
- Module: stable dotted name (e.g., `germplasm.accession_passport`).
- Cell type: existing architecture form (`cell_type.germplasm_passport`).
- Cell instance: runtime identity.
- Placement shard: explicit placement identity/key.

**Principles:** prefer domain language over implementation language; one canonical singular concept per entity; reserve `api`, `router`, `database`, `repository`, `worker`, `page`, `component`, `connector`, `tool` for technical concepts (not domain-module names); do not embed protocol versions in module identity.

---

## Module admission checklist (from ideal model §10)

Before admitting a candidate module into an implementation slice:
1. What real user workflow or scientific question does this serve?
2. What is the canonical concept and why is it not a duplicate?
3. Who owns the authoritative facts and what is explicitly outside the boundary?
4. What stable inputs/outputs/identifiers/state transitions/invariants define it?
5. Which modules does it read from/write to/notify? (dependency-edge kinds explicit)
6. Which tenant, actor, role, data scopes apply?
7. Which external standard/profile is relevant? (supported/partial/unsupported ops)
8. What provenance, uncertainty, correction, retention, audit, replay behavior is required?
9. What contract/domain/persistence/integration/failure/browser-journey/scientific verification proves it works?
10. Does it justify a new capability pack? A new cell type? If not, keep as module of existing pack.

---

## Status types (from ideal model §10)

`current_verified` | `current_partial` | `target_candidate` | `decision_required` | `deferred` | `prototype_only` | `rejected`

A status must not be inferred just because a route exists, a schema was drafted, a type compiles, a UI is visible, or a research report lists the name.

---

## Next step (per ideal model §11 final recommendation)

> "The first concrete next step should be a review of this taxonomy and the unresolved ownership markers—not a bulk refactor or a one-cell-per-module implementation."

**Recommended:** Review this catalog + unresolved ownership markers (§ above) with the team. Once ownership is resolved, pick one user-valued vertical slice (recommendation: germplasm passport, C1) and implement end-to-end with full verification. Only then expand.
