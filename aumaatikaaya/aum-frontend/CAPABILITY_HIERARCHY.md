# BijMantra Capability Hierarchy — BrAPI-Informed

> **Date:** 2026-08-21  
> **Source:** `../BrAPI_reference_API_standard_plant_breeding/Specification/README.md:1` (BrAPI V2.1: Core, Germplasm, Genotyping, Phenotyping)
> **Directive:** Resolve `seed-bank` vs `genomics/ld-analysis` level confusion before further Plant Breeding migrations.  
> **Status:** Proposed, pending approval — `ld-analysis` paused at `divisions/plant-sciences/genomics/ld-analysis:1`.

## BrAPI Ground Truth

```
BrAPI V2.1 is the plant-breeding data exchange standard, 4 modules only:
├── BrAPI-Core       → Programs, Trials, Studies, Locations, People, Lists
├── BrAPI-Germplasm  → Germplasm, Germplasm Attributes, Seed Lots, Crosses, Pedigree, Progeny
├── BrAPI-Genotyping → Samples, Markers, Variant Sets, Variants, Call Sets, Calls, References, Reads, Vendor Orders, GenomeMaps/LinkageGroup
└── BrAPI-Phenotyping→ Observation Units, Observations, Observation Variables, Traits, Scales, Methods, Images
No module for LD, GWAS, QTL, Genomic Selection — those are analytical computations consuming BrAPI data.
```

## Corrected BijMantra Levels

```
BijMantra (modular monolith)
│
├── Seed Bank                         ← major capability, conservation invariant
│   ├── Accessions (passport view, but inventory lifecycle)
│   ├── Vaults / Inventory / Storage
│   ├── Conservation / Viability / Regeneration
│   └── Exchange (MCPD, GRIN, MTA) — MCPD passport fields via germplasm public API
│
├── Plant Breeding                    ← major domain, aligns with BrAPI overall scope
│   ├── Germplasm        (BrAPI-Germplasm)
│   ├── Trials/Studies   (BrAPI-Core: Programs/Trials/Studies + Locations)
│   ├── Phenotyping      (BrAPI-Phenotyping)
│   ├── Genotyping       (BrAPI-Genotyping: Samples/Variants/Calls)
│   └── Genomic Analysis (BijMantra analytical, non-BrAPI — consumes Genotyping+Phenotyping+Germplasm)
│       ├── Linkage Disequilibrium Analysis (ld-analysis)
│       ├── QTL Mapping
│       ├── GWAS
│       └── Genomic Selection
│   └── Breeding Workflows (Crosses, Pedigree, Selection — uses Germplasm + Trials)
│
├── Field Research                    ← major (field/soil/agronomy, not necessarily plant-breeding sub)
│   ├── Field Operations
│   └── Soil
│
├── Knowledge / AI / Administration / Commercial (separate majors)
```

## Current Flat Structure (Suspect)

```
capabilities/ (flat, pre-correction)
├── seed-bank/        ← GOOD (major)
├── germplasm/        ← should be plant-breeding/germplasm
├── breeding/         ← contains BrAPI-Core Trials/Studies + Crosses — should be plant-breeding/{trials,breeding-workflows}
├── trials/           ← duplicate of breeding's trials — should be plant-breeding/trials
├── phenotyping/      ← should be plant-breeding/phenotyping
├── genomics/         ← conflates BrAPI-Genotyping (data) + Genomic Analysis (LD/QTL) — should split
├── field/            ← should be field-research/field or plant-breeding/field?
├── soil/             ← field-research/soil
```

## Target Structure (Proposed)

```
frontend/src/capabilities/
├── seed-bank/                          ← top-level, unchanged (29 files migrated, accession-search preserved)
├── plant-breeding/                     ← NEW composite top-level
│   ├── manifest.ts                     ← aggregates sub-capability manifests
│   ├── index.ts                        ← public boundary re-exports sub-packs
│   ├── germplasm/                      ← moved from top-level germplasm (10 pages, domain/data)
│   ├── trials/                         ← moved from top-level trials + breeding's trials
│   ├── phenotyping/                    ← moved from top-level phenotyping
│   ├── genotyping/                     ← NEW sub-pack for BrAPI-Genotyping (Samples/Variants)
│   ├── genomic-analysis/               ← NEW sub-pack for analytical (ld-analysis, qtl, gwas) — was genomics
│   │   └── ld-analysis/                ← paused, will move from divisions/plant-sciences/genomics/ld-analysis:1
│   └── breeding-workflows/             ← NEW sub-pack for Crosses/Pedigree/Selection (currently in breeding)
├── field-research/                     ← NEW top-level (or keep field/soil flat with composite manifest)
│   ├── field/
│   └── soil/
├── knowledge/ ai/ administration/ commercial/ (unchanged majors)
```

## Migration Rule for Ambiguous Modules

> A module belongs to the capability that owns its primary business invariant and lifecycle — not the screen where it is consumed.

- `ld-analysis` → `plant-breeding/genomic-analysis/ld-analysis` (computes LD from genotype, not field orchestration)
- `accession-search` in seed-bank → split: passport fields → `plant-breeding/germplasm/domain`, inventory fields → `seed-bank/domain`, UI preserved behind shim per `seed-bank/OWNERSHIP_MAP.md:1`
- `agronomy` → `field-research/field` (proven `field/data/agronomyClient:1` pattern) — keep as `plant-breeding` sub only if field trials are breeding-specific.

## Registry Transition

```
capabilities/<cap>/manifest.ts  →  app/composition  →  platform/workspace (generic infra)
         ↓                                ↓
   capability metadata              workspace/navigation composition

framework/registry/divisions.ts:1 (726 lines) = temporary adapter deriving from manifests until deleted.
platform/workspace:1 provides generic workspace infra only, not business capability source of truth.
```

## Next Step

1. Create `capabilities/plant-breeding/` composite with `manifest.ts:1` aggregating sub-packs.
2. Move `capabilities/germplasm:1` → `capabilities/plant-breeding/germplasm:1` with shim at old `@/capabilities/germplasm:1`.
3. Then `trials`, `phenotyping`, `genotyping` (new), `genomic-analysis/ld-analysis` via same ownership gate, no bulk `from '../' → '@/` rewrite.

Do not migrate `ld-analysis → genomics` as top-level peer — await hierarchy sign-off.
