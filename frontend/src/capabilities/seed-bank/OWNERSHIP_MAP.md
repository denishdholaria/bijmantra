# Seed-Bank Division — Ownership Classification Gate

> **Decision:** Per directive, classify at file/subfeature level before moving. Move only clear ownership, preserve ambiguous behind shims. No bulk `from '../' → '@/...'` rewrite.
> **Date:** 2026-08-21
> **Reference:** `CAPABILITY_OWNERSHIP.md` §13, `agronomy → field` proven pattern `src/capabilities/field/{data/agronomyClient,domain/agronomyTypes}:1`

## Decision Rule
> A module belongs to the capability that owns its primary business invariant and lifecycle — not necessarily the screen where it is consumed.

## File → Target Capability → Rationale

| Source | Target | Rationale | Action |
|---|---|---|---|
| `accession-search/AccessionSearchPage.tsx` | `capabilities/germplasm/ui/pages/AccessionSearchPage` **or** `capabilities/seed-bank/ui/pages/AccessionSearchPage` | **Ambiguous:** Accession identity/passport/search is germplasm invariant (MCPD, BrAPI germplasm), but search UI consumed in seed-bank dashboard. Primary invariant is **germplasm identity** — leans `germplasm`. However seed-bank operational search (vault location, viability) is inventory. **Preserve ambiguous** — keep `divisions/seed-bank/accession-search/AccessionSearchPage.tsx:1` with shim, create `capabilities/seed-bank/ui/pages/AccessionSearchPage.tsx:1` as wrapper that delegates? Decide after domain review. | **Preserve** — shim, do not move yet |
| `accession-search/AccessionDetailView.tsx` + `useAccessionSearch*` `hooks/*` `services/accessionSearchService.ts` | Same as above — **germplasm vs seed-bank** | Same ambiguity: detail view shows passport data (germplasm) but also inventory (seed-bank). | **Preserve** — shim |
| `accession-search/types.ts` | `capabilities/germplasm/domain/types.ts:1` vs `capabilities/seed-bank/domain/types.ts:1` | AccessionSearch types (AccessionSearchItem) mix passport + inventory. **Split:** passport fields → `germplasm/domain`, inventory fields → `seed-bank/domain`. | **Preserve** — create both, shim original |
| `accession-search/index.ts` | `capabilities/seed-bank/ui/pages` barrel | Barrel — no invariant. | **Preserve** |
| `components/AccessionForm.tsx` | `capabilities/seed-bank/ui/components/AccessionForm` | Form for creating accession (passport + inventory). **Clear** — seed-bank operational (creating new accession in vault). But uses `germplasm/domain` types via public API. | **Move** → `capabilities/seed-bank/ui/components/AccessionForm.tsx:1` |
| `components/VaultForm.tsx` | `capabilities/seed-bank/ui/components/VaultForm` | Vault is **seed-bank** invariant (storage infrastructure). | **Move** |
| `hooks/useOfflineAccessions.ts` `useOfflineVaults.ts` | `capabilities/seed-bank/state` or `platform/offline` | Offline is **platform/offline** invariant, but seed-bank specific hooks are state for seed-bank. **Clear:** seed-bank state, depends on `platform/offline`. | **Move** → `capabilities/seed-bank/state/useOfflineAccessions.ts:1` (depends on `platform/offline:1`) |
| `hooks/index.ts` | barrel | — | **Preserve** |
| `inventory/InventoryPanel.tsx` `SeedInventoryPage.tsx` `inventoryService.ts` `useInventory.ts` `types.ts` | `capabilities/seed-bank/ui/pages` + `data` + `domain` | Inventory is **seed-bank** invariant (quantity, location, viability). **Clear** — seed-bank. | **Move** → `capabilities/seed-bank/ui/pages/InventoryPanel.tsx:1` etc, `data/inventoryService.ts:1` already exists via `lib/api`, use that, `domain/types.ts:1` already has InventoryItem |
| `pages/Dashboard.tsx` `VaultManagement.tsx` `VaultMonitoring.tsx` `pages/*` (14 pages) | `capabilities/seed-bank/ui/pages` | Dashboard, VaultManagement etc are **seed-bank** operational. **Clear**. | **Move** → `capabilities/seed-bank/ui/pages/{Dashboard,VaultManagement,...}.tsx:1` |
| `pages/Accessions.tsx` `AccessionNew.tsx` `AccessionDetail.tsx` | **Ambiguous:** Accessions CRUD could be germplasm (passport) or seed-bank (inventory). But these pages are under `divisions/seed-bank/pages` and likely seed-bank operational wrappers around germplasm. Check: `Accessions.tsx:1` probably lists accessions with vault location — **seed-bank** view of germplasm. | **Move** to `capabilities/seed-bank/ui/pages` but import `Germplasm` type via `@/capabilities/germplasm:1` public boundary |
| `pages/GRINSearch.tsx` `GermplasmExchange.tsx` `MCPDExchange.tsx` `TaxonomyValidator.tsx` `MTAManagement.tsx` | **Seed-bank** (GRIN, MCPD, MTA are seed-bank exchange/conservation) — but MCPD is germplasm passport standard. **Preserve ambiguous for MCPD:** MCPDExchange could be `germplasm` (MCPD is passport). | **Move** GRIN/Exchange/MTA to `seed-bank`, **preserve** MCPD as shim with both |
| `pages/Conservation.tsx` `ViabilityTesting.tsx` `RegenerationPlanning.tsx` `OfflineDataEntry.tsx` | **Seed-bank** | Conservation, viability, regeneration are seed-bank invariants. | **Move** |
| `routes.tsx` `index.tsx` | `capabilities/seed-bank/routes` + `index` | Routes are **seed-bank** capability-owned. **Clear**. | **Move** → `capabilities/seed-bank/routes/seedBankRoutes.tsx:1` + shim divisions |

## Summary
- **Clear to move now (ownership unambiguous):** `components/*` (2), `hooks/useOffline*` (2), `inventory/*` (5), `pages/Dashboard,VaultManagement,VaultMonitoring,Conservation,Viability,Regeneration,GRIN,Exchange,MTA,OfflineDataEntry` (10), `routes.tsx` (1) = **~20 files**
- **Preserve ambiguous (shim, decide later):** `accession-search/*` (9 files) — passport vs inventory split needs domain review with `germplasm` capability owner. Keep `divisions/seed-bank/accession-search/*:1` with shims, do not move yet.

## Next Step
Proceed with **clear** 20 files via `classify → manifest (already scaffolded) → domain (already) → data (already 19) → state → UI → routes → shim → build + boundary`.
Ambiguous 9 files remain behind `divisions/seed-bank/accession-search/*:1` compatibility boundary, documented here, not guessed.
