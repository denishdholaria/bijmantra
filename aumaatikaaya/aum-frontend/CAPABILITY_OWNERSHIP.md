# BijMantra Frontend — Capability Ownership Map

> Pre-production architecture research — Rust Cell Platform: Architecture Closure and Reference Fabric Construction
> Date: 2026-08-21

This document records the ownership classification required by §12 (§4 decision process).

## Decision Process

```
Is it specific to one product capability?
  YES -> capabilities/<capability>/
  NO  -> Cross-cutting infra -> platform/ or genuinely reusable -> shared/
```

## 1. Horizontal -> Target Classification

| Source | File/Pattern | Owner | Rationale |
|---|---|---|---|
| `pages/Germplasm*.tsx` (10) | Germplasm list/detail/form/edit/comparison/passport/search/collection | `capabilities/germplasm/ui/pages` | Germplasm product capability owns its pages §22 |
| `components/germplasm/*` | GermplasmSummaryPanel, TraitsSummary, AddToListDialog | `capabilities/germplasm/ui/components` | Domain widget, not shared §23 |
| `divisions/germplasm/collections/*` | GermplasmCollectionPage | `capabilities/germplasm/ui/pages` | Same business concept (§13) — eliminate duplicate hierarchy |
| `lib/api/brapi/germplasm/*` | germplasm.ts, types.ts, crosses (pedigree part) | `capabilities/germplasm/data` + `domain/types` | Capability-specific BrAPI communication §5 |
| `lib/api/breeding/germplasm-collection.ts` | collections | `capabilities/germplasm/data` | Germplasm collections |
| `lib/api/breeding/germplasm-search.ts` | search | `capabilities/germplasm/data` | Germplasm search |
| `lib/api/breeding/germplasm-comparison.ts` | comparison | `capabilities/germplasm/data` | Germplasm comparison |
| `lib/api/breeding/pedigree-analysis.ts` | pedigree | `capabilities/germplasm/data` (shared with breeding) | Pedigree is germplasm lineage; breeding consumes via public API §11 |
| `routes/breeding.tsx` germplasm routes (8) | `/germplasm*` | `capabilities/germplasm/routes` | Routes owned by capability §21 |
| `api/` (8 legacy BrAPI) | legacy clients | `platform` (to be deprecated) or deleted | Gen1 auth-less, superseded by `lib/api/core/client` |
| `components/ui/*` | Button, Card, Dialog etc (30+) | `shared/ui` | Genuinely capability-neutral §23 |
| `components/common/*` | generic primitives | `shared/ui` | Neutral |
| `components/germplasm` vs other domain components | PedigreeTree, GermplasmSelector etc | owning capability, NOT shared | §23 anti-dumping |
| `hooks/useDebounce.ts`, `useLocalStorage.ts` etc | generic | `shared/hooks` | Reusable |
| `platform/ai-runtime/useReevuChat.ts`, `useReevuVoice.ts` | AI | `platform/ai-runtime` | Cross-cutting AI runtime |
| `hooks/useWorkspace.ts` etc | workspace | `platform/workspace` | Infra |
| `store/auth.ts`, `store/workspaceStore.ts` | auth/workspace | `platform/auth`, `platform/workspace` | Infra §16 |
| `store/germplasmStore.ts` (if existed) | germplasm state | `capabilities/germplasm/state` | Capability state §5 |
| `services/BackgroundSyncService.ts` | sync | `platform/sync` (offline) | Infra §16 |
| `services/EarthEngineService.ts` | earth engine | `capabilities/field` or `platform/compute` pending | Depends: generic WASM -> platform/compute, field-specific -> field |
| `lib/api-helpers.ts`, `lib/logger.ts` etc | generic utils | `shared/lib` | §17 — inspect each; avoid `shared/lib` dumping ground |
| `lib/sync/*`, `framework/sync/*` | sync engines (5) | `platform/sync` + `platform/offline` | Converge (§2 analysis) |
| `framework/auth/*` | auth infra | `platform/auth` | §15 |
| `framework/shell/*` | BijMantraDesktop, Dock, etc | `app/shell` (composition) + `platform/workspace` | §15: shell/layout -> app/shell |
| `framework/routing/*` | createDivisionRoutes, routeTree | `app/routing` | §15 |
| `framework/registry/divisions.ts` | division registry (726 lines) | `app/composition` + `platform/workspace` | Navigation single-source §7 — will be decomposed into capability manifests |
| `framework/registry/capabilities.ts` | capability manifests | `platform/auth` + `app/composition` | Keep as platform contract |
| `types/workspace.ts` | workspace types | `platform/workspace` or `shared/types` if primitive | §18 |
| `types/*` germplasm types | Germplasm interfaces | `capabilities/germplasm/domain` | §18 |
| `wasm/*` | WASM loaders | `platform/compute` if generic, `capabilities/genomics` if genomics-specific | §19 |
| `styles/prakruti.css` etc | design tokens | `shared/design` (global) + `app/styles` (app-level) | §20 |
| `divisions/seed-bank/*` | accessions, vaults | `capabilities/seed-bank` (proposed) | Related but distinct from germplasm passport (§13) — may be sub-capability |
| `divisions/plant-sciences/genomics/*` | LD, viewer | `capabilities/genomics` | §13 |
| `features/ai-chat/*` | AI chat | `platform/ai-runtime` or `capabilities/ai` | Platform if infra, capability if product feature (§14) |
| `lib/i18n/*` | i18n | `shared/lib` or `platform` | Generic |
| `lib/tracing/*` | tracing | `platform` | Infra |

## 2. Germplasm Reference Pack — File Manifest

```
capabilities/germplasm/
├── manifest.ts               # public declaration §8
├── index.ts                  # public boundary §10
├── domain/
│   ├── types.ts              # canonical Germplasm types §5 domain
│   └── constants.ts          # biologicalStatusMap, pageSize
├── data/                     # BrAPI + BijMantra adapters §5 data
│   └── index.ts              # GermplasmService, Collection, Search, Comparison
├── application/              # workflows §5
│   └── index.ts
├── state/                    # placeholder — no client state yet §5
├── ui/
│   ├── pages/                # 10 pages §5 ui
│   ├── components/           # 3 domain widgets
│   └── hooks/                # useGermplasmList/Detail/Delete
├── routes/
│   └── index.tsx             # 8 routes §21
└── tests/                    # capability tests
```

Physical migration: copy `src/pages/Germplasm*` -> `capabilities/germplasm/ui/pages/` then replace legacy with re-export shims. Same for `components/germplasm/*` and `lib/api/*` subsets. Validated via build/typecheck §30.

## 3. Divisions Special Handling (§13)

`divisions/` (24) will NOT become a top-level layer. Each division classified:

- `plant-sciences`, `agronomy`, `soil`, `soil-nutrients`, `field`, `harvest`, `nursery`, `irrigation`, `water-irrigation` -> `capabilities/field`, `soil`, `phenotyping` etc based on responsibility, not folder name.
- `seed-bank` -> `capabilities/seed-bank` (proposed) or merged into `germplasm` if same bounded context — decision pending, preserve temporarily.
- `germplasm` -> `capabilities/germplasm` (completed as reference).
- Duplicate concepts (e.g., `GermplasmCollection` in both `pages/` and `divisions/germplasm`) will be eliminated after verification.

## 4. Next Capabilities (incremental §25)

1. Germplasm (done) -> verify -> refine pattern
2. Breeding (programs/trials/studies/locations/crosses/traits/observations) -> `capabilities/breeding`
3. Field (field-book, layout, map, planning) -> `capabilities/field`
4. Phenotyping / Genomics -> split `plant-sciences`
5. Iterate until horizontal folders empty.

## 5. Dependency Direction Enforcement (§11)

```
app -> platform/shared
capability -> platform/shared
capability A -> capability B public API only (no deep imports)
shared -/-> capability, platform -/-> capability
```

Check via `scripts/check-capability-boundaries.mjs`: no `capabilities/<a>/.../internal` deep imports, no cycles, no `platform -> capabilities`.

## 6. Enable/Disable (§27)

`config/capabilities.ts:1` reads `VITE_ENABLED_CAPABILITIES`. `app/composition/capabilities.ts:1` assembles only enabled manifests/routes. No `if (germplasmEnabled)` scattered.
