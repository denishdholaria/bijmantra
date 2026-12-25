# Strata Depth Flattening — Implementation Plan (Option C: Hybrid)

> **Goal:** Reduce navigation depth from 3 levels (Division → Section → Page) to a hybrid: flatten small divisions (≤8 pages) to 2 levels, keep sections with auto-expand for large divisions (>8 pages).
> **Status:** IMPLEMENTED (Phase 1+2). ShellSidebar + ContextualTabs updated. Remaining: Mahasarthi/Breadcrumbs (no changes needed — they handle sections which still exist in data).
> **Risk level:** Medium-High (touches navigation UI, tests, route manifest).

---

## 1. Current state

- **150** STRATA destinations: 1 at depth 1, 8 at depth 2, 141 at depth 3.
- 19 visible divisions, each with 1–7 sections, each section with 1–13 pages.
- Navigation components: `ShellSidebar`, `Mahasarthi`, `MahasarthiDock`, `MahasarthiNav`, `DivisionNavigation`, `Breadcrumbs`, `ContextualTabs`, `navigation-derived.ts`, `routeDiscovery.ts`.
- Tests: `shellNavigationResolver.test.ts`, `BijMantraDesktop.test.tsx`, `shellRouteVisitRecorder.test.ts`, `divisionNavigationProjection.test.ts`, `MahasarthiBreadcrumbs.test.tsx`, `MahasarthiStrata.test.tsx`, `workspaceRouteCoverage.test.ts`, `routeAccessibility.test.ts`.

## 1b. Current menu tree (depth 3)

```
CURRENT MENU TREE (depth 3): Division → Section → Page

Crop Protection (5)
  └── Crop Protection (5)
        └── Abiotic Stress  →  /abiotic-stress
        └── Disease Risk  →  /crop-protection/disease-risk-forecast
        └── Pest Observations  →  /crop-protection/pest-observations
        └── Disease Atlas  →  /disease-atlas
        └── Disease Resistance  →  /disease-resistance
AI (5)
  └── REEVU (5)
        └── AI Settings  →  /ai-settings
        └── AI Vision  →  /ai-vision
        └── DevGuru  →  /devguru
        └── Insights  →  /insights
        └── REEVU  →  /reevu
Genotyping (8)
  └── Genotyping (8)
        └── Allele Matrix  →  /allelematrix
        └── Calls  →  /calls
        └── Genome Maps  →  /genomemaps
        └── Plates  →  /plates
        └── References  →  /references
        └── Samples  →  /samples
        └── New Sample  →  /samples/new
        └── Variants  →  /variants
Home (2)
  └── Analytics (1)
        └── Analytics  →  /apex-analytics
  └── Dashboard (1)
        └── Dashboard  →  /dashboard
Administration (7)
  └── System (3)
        └── Audit Log  →  /auditlog
        └── Offline Mode  →  /offline
        └── System Health  →  /system-health
  └── General (4)
        └── Profile  →  /profile
        └── Settings  →  /settings
        └── Team  →  /team-management
        └── Users  →  /users
Genomics (14)
  └── Breeding Methods (5)
        └── BLUP Calculator  →  /breeding-value-calculator
        └── Breeding Values  →  /breeding-values
        └── Doubled Haploid  →  /doubled-haploid
        └── Genomic Selection  →  /genomic-selection
        └── Speed Breeding  →  /speed-breeding
  └── Genomics (6)
        └── Genetic Diversity  →  /genetic-diversity
        └── Haplotypes  →  /haplotype-analysis
        └── LD Analysis  →  /linkage-disequilibrium
        └── Molecular Breeding  →  /molecular-breeding
        └── Parentage  →  /parentage-analysis
        └── Population Genetics  →  /population-genetics
  └── Multi-Env Analysis (3)
        └── G×E Interaction  →  /gxe-interaction
        └── Marker-Assisted Selection  →  /marker-assisted-selection
        └── QTL Mapping  →  /qtl-mapping
Phenotyping (13)
  └── Phenotyping (13)
        └── Comparison  →  /comparison
        └── Data Quality  →  /dataquality
        └── Events  →  /events
        └── Images  →  /images
        └── Observations  →  /observations
        └── Collect Data  →  /observations/collect
        └── Observation Units  →  /observationunits
        └── Ontologies  →  /ontologies
        └── Phenomic Selection  →  /phenomic-selection
        └── Phenomic Upload  →  /phenomic-upload
        └── Phenotype Analysis  →  /phenotype-analysis
        └── Scales  →  /scales
        └── Traits  →  /traits
Crop Intelligence (5)
  └── Crop Intelligence (5)
        └── Crop Health  →  /crop-health
        └── Crop Suitability  →  /crop-intelligence/crop-suitability
        └── GDD Tracker  →  /crop-intelligence/gdd-tracker
        └── Fertilizer Calculator  →  /fertilizer
        └── Yield Predictor  →  /yield-predictor
Breeding (22)
  └── Selection (9)
        └── Cross Prediction  →  /cross-prediction
        └── Gain Calculator  →  /genetic-gain-calculator
        └── Gain Tracker  →  /genetic-gain-tracker
        └── Genetic Gain  →  /geneticgain
        └── Parent Selection  →  /parent-selection
        └── Rankings  →  /performance-ranking
        └── Selection Decision  →  /selection-decision
        └── Index Calculator  →  /selection-index-calculator
        └── Selection Index  →  /selectionindex
  └── Crossing (7)
        └── Crosses  →  /crosses
        └── Cross Planning  →  /crossingplanner
        └── Crossing Projects  →  /crossingprojects
        └── Pedigree  →  /pedigree
        └── 3D Pedigree  →  /pedigree-3d
        └── Planned Crosses  →  /plannedcrosses
        └── Progeny  →  /progeny
  └── Breeding (6)
        └── Locations  →  /locations
        └── Pipeline  →  /pipeline
        └── Programs  →  /programs
        └── Seasons  →  /seasons
        └── Studies  →  /studies
        └── Trials  →  /trials
Knowledge (6)
  └── Federated Assets (1)
        └── Federated Assets  →  /data/federated-assets
  └── Glossary (1)
        └── Glossary  →  /glossary
  └── Help Center (1)
        └── Help Center  →  /help
  └── Knowledge Graph (1)
        └── Knowledge Graph  →  /knowledge-graph
  └── Research Assets (1)
        └── Research Assets  →  /knowledge/research-assets
  └── Training Hub (1)
        └── Training Hub  →  /knowledge/training
Trials (6)
  └── Trials (6)
        └── Experiment Designer  →  /experiment-designer
        └── Stability Analysis  →  /stability-analysis
        └── Trial Network  →  /trial-network
        └── Trial Summary  →  /trial-summary
        └── Trial Design  →  /trialdesign
        └── Trial Planning  →  /trialplanning
Field (10)
  └── Field Ops (10)
        └── Field Map  →  /field-map
        └── Field Planning  →  /field-planning
        └── Field Scanner  →  /field-scanner
        └── Field Book  →  /fieldbook
        └── Field Layout  →  /fieldlayout
        └── Harvest Log  →  /harvest-log
        └── Labels  →  /labels
        └── Nursery  →  /nursery
        └── Plot History  →  /plot-history
        └── Yield Map  →  /yieldmap
Germplasm (6)
  └── Germplasm (6)
        └── Germplasm  →  /germplasm
        └── Collection  →  /germplasm-collection
        └── Compare  →  /germplasm-comparison
        └── Passport  →  /germplasm-passport
        └── Search  →  /germplasm-search
        └── New Accession  →  /germplasm/new
Seed Bank (12)
  └── Overview (4)
        └── Dashboard  →  /seed-bank
        └── Vault Monitoring  →  /seed-bank/monitoring
        └── Offline Data Entry  →  /seed-bank/offline
        └── Vault Management  →  /seed-bank/vault
  └── Accession Search (2)
        └── Accession Search  →  /seed-bank/accessions
        └── Register New  →  /seed-bank/accessions/new
  └── Conservation (3)
        └── Conservation Status  →  /seed-bank/conservation
        └── Regeneration Planning  →  /seed-bank/regeneration
        └── Viability Testing  →  /seed-bank/viability
  └── Exchange (3)
        └── Germplasm Exchange  →  /seed-bank/exchange
        └── MCPD Exchange  →  /seed-bank/mcpd
        └── MTA Management  →  /seed-bank/mta
Seed Operations (9)
  └── Inventory (3)
        └── Alerts  →  /seed-operations/alerts
        └── Seed Lots  →  /seed-operations/lots
        └── Warehouse  →  /seed-operations/warehouse
  └── Lab Testing (3)
        └── Certificates  →  /seed-operations/certificates
        └── Samples  →  /seed-operations/samples
        └── Tests  →  /seed-operations/testing
  └── Dispatch (3)
        └── Create Dispatch  →  /seed-operations/dispatch
        └── History  →  /seed-operations/dispatch-history
        └── Firms  →  /seed-operations/firms
Sensor Networks (5)
  └── Sensor Networks (5)
        └── Dashboard  →  /sensor-networks
        └── Aggregates  →  /sensor-networks/aggregates
        └── Alerts  →  /sensor-networks/alerts
        └── Devices  →  /sensor-networks/devices
        └── Live Data  →  /sensor-networks/live
Soil (6)
  └── Soil & Nutrients (6)
        └── Soil Analysis  →  /soil-analysis
        └── Nutrient Dashboard  →  /soil-nutrients
        └── Carbon Tracker  →  /soil-nutrients/carbon
        └── Prescriptions  →  /soil-nutrients/prescriptions
        └── Soil Health  →  /soil-nutrients/soil-health
        └── Soil Tests  →  /soil-nutrients/soil-tests
Sustainability (1)
  └── Roadmap Preview (1)
        └── Sustainability  →  /sustainability
Water & Irrigation (8)
  └── Overview (1)
        └── Dashboard  →  /water-irrigation
  └── Monitoring (3)
        └── Aquifer Monitor  →  /water-irrigation/aquifer
        └── Water Footprint  →  /water-irrigation/footprint
        └── Soil Moisture  →  /water-irrigation/moisture
  └── Irrigation (4)
        └── Water Balance  →  /water-irrigation/balance
        └── Deficit Irrigation  →  /water-irrigation/deficit
        └── ET Calculator  →  /water-irrigation/et
        └── Irrigation Schedules  →  /water-irrigation/schedules
```

## 1c. Proposed menu tree (hybrid — small divisions flat, large keep sections)

```
PROPOSED MENU TREE (hybrid: small divisions flat, large divisions keep sections)

Crop Protection (5) [FLAT]
  └── Abiotic Stress  →  /abiotic-stress
  └── Disease Risk  →  /crop-protection/disease-risk-forecast
  └── Pest Observations  →  /crop-protection/pest-observations
  └── Disease Atlas  →  /disease-atlas
  └── Disease Resistance  →  /disease-resistance

AI (5) [FLAT]
  └── AI Settings  →  /ai-settings
  └── AI Vision  →  /ai-vision
  └── DevGuru  →  /devguru
  └── Insights  →  /insights
  └── REEVU  →  /reevu

Genotyping (8) [FLAT]
  └── Allele Matrix  →  /allelematrix
  └── Calls  →  /calls
  └── Genome Maps  →  /genomemaps
  └── Plates  →  /plates
  └── References  →  /references
  └── Samples  →  /samples
  └── New Sample  →  /samples/new
  └── Variants  →  /variants

Home (2) [FLAT]
  └── Analytics  →  /apex-analytics
  └── Dashboard  →  /dashboard

Administration (7) [FLAT]
  └── Audit Log  →  /auditlog
  └── Offline Mode  →  /offline
  └── System Health  →  /system-health
  └── Profile  →  /profile
  └── Settings  →  /settings
  └── Team  →  /team-management
  └── Users  →  /users

Genomics (14) [SECTIONS]
  └── Breeding Methods (5)
        └── BLUP Calculator  →  /breeding-value-calculator
        └── Breeding Values  →  /breeding-values
        └── Doubled Haploid  →  /doubled-haploid
        └── Genomic Selection  →  /genomic-selection
        └── Speed Breeding  →  /speed-breeding
  └── Genomics (6)
        └── Genetic Diversity  →  /genetic-diversity
        └── Haplotypes  →  /haplotype-analysis
        └── LD Analysis  →  /linkage-disequilibrium
        └── Molecular Breeding  →  /molecular-breeding
        └── Parentage  →  /parentage-analysis
        └── Population Genetics  →  /population-genetics
  └── Multi-Env Analysis (3)
        └── G×E Interaction  →  /gxe-interaction
        └── Marker-Assisted Selection  →  /marker-assisted-selection
        └── QTL Mapping  →  /qtl-mapping

Phenotyping (13) [SECTIONS]
  └── Phenotyping (13)
        └── Comparison  →  /comparison
        └── Data Quality  →  /dataquality
        └── Events  →  /events
        └── Images  →  /images
        └── Observations  →  /observations
        └── Collect Data  →  /observations/collect
        └── Observation Units  →  /observationunits
        └── Ontologies  →  /ontologies
        └── Phenomic Selection  →  /phenomic-selection
        └── Phenomic Upload  →  /phenomic-upload
        └── Phenotype Analysis  →  /phenotype-analysis
        └── Scales  →  /scales
        └── Traits  →  /traits

Crop Intelligence (5) [FLAT]
  └── Crop Health  →  /crop-health
  └── Crop Suitability  →  /crop-intelligence/crop-suitability
  └── GDD Tracker  →  /crop-intelligence/gdd-tracker
  └── Fertilizer Calculator  →  /fertilizer
  └── Yield Predictor  →  /yield-predictor

Breeding (22) [SECTIONS]
  └── Selection (9)
        └── Cross Prediction  →  /cross-prediction
        └── Gain Calculator  →  /genetic-gain-calculator
        └── Gain Tracker  →  /genetic-gain-tracker
        └── Genetic Gain  →  /geneticgain
        └── Parent Selection  →  /parent-selection
        └── Rankings  →  /performance-ranking
        └── Selection Decision  →  /selection-decision
        └── Index Calculator  →  /selection-index-calculator
        └── Selection Index  →  /selectionindex
  └── Crossing (7)
        └── Crosses  →  /crosses
        └── Cross Planning  →  /crossingplanner
        └── Crossing Projects  →  /crossingprojects
        └── Pedigree  →  /pedigree
        └── 3D Pedigree  →  /pedigree-3d
        └── Planned Crosses  →  /plannedcrosses
        └── Progeny  →  /progeny
  └── Breeding (6)
        └── Locations  →  /locations
        └── Pipeline  →  /pipeline
        └── Programs  →  /programs
        └── Seasons  →  /seasons
        └── Studies  →  /studies
        └── Trials  →  /trials

Knowledge (6) [FLAT]
  └── Federated Assets  →  /data/federated-assets
  └── Glossary  →  /glossary
  └── Help Center  →  /help
  └── Knowledge Graph  →  /knowledge-graph
  └── Research Assets  →  /knowledge/research-assets
  └── Training Hub  →  /knowledge/training

Trials (6) [FLAT]
  └── Experiment Designer  →  /experiment-designer
  └── Stability Analysis  →  /stability-analysis
  └── Trial Network  →  /trial-network
  └── Trial Summary  →  /trial-summary
  └── Trial Design  →  /trialdesign
  └── Trial Planning  →  /trialplanning

Field (10) [SECTIONS]
  └── Field Ops (10)
        └── Field Map  →  /field-map
        └── Field Planning  →  /field-planning
        └── Field Scanner  →  /field-scanner
        └── Field Book  →  /fieldbook
        └── Field Layout  →  /fieldlayout
        └── Harvest Log  →  /harvest-log
        └── Labels  →  /labels
        └── Nursery  →  /nursery
        └── Plot History  →  /plot-history
        └── Yield Map  →  /yieldmap

Germplasm (6) [FLAT]
  └── Germplasm  →  /germplasm
  └── Collection  →  /germplasm-collection
  └── Compare  →  /germplasm-comparison
  └── Passport  →  /germplasm-passport
  └── Search  →  /germplasm-search
  └── New Accession  →  /germplasm/new

Seed Bank (12) [SECTIONS]
  └── Overview (4)
        └── Dashboard  →  /seed-bank
        └── Vault Monitoring  →  /seed-bank/monitoring
        └── Offline Data Entry  →  /seed-bank/offline
        └── Vault Management  →  /seed-bank/vault
  └── Accession Search (2)
        └── Accession Search  →  /seed-bank/accessions
        └── Register New  →  /seed-bank/accessions/new
  └── Conservation (3)
        └── Conservation Status  →  /seed-bank/conservation
        └── Regeneration Planning  →  /seed-bank/regeneration
        └── Viability Testing  →  /seed-bank/viability
  └── Exchange (3)
        └── Germplasm Exchange  →  /seed-bank/exchange
        └── MCPD Exchange  →  /seed-bank/mcpd
        └── MTA Management  →  /seed-bank/mta

Seed Operations (9) [SECTIONS]
  └── Inventory (3)
        └── Alerts  →  /seed-operations/alerts
        └── Seed Lots  →  /seed-operations/lots
        └── Warehouse  →  /seed-operations/warehouse
  └── Lab Testing (3)
        └── Certificates  →  /seed-operations/certificates
        └── Samples  →  /seed-operations/samples
        └── Tests  →  /seed-operations/testing
  └── Dispatch (3)
        └── Create Dispatch  →  /seed-operations/dispatch
        └── History  →  /seed-operations/dispatch-history
        └── Firms  →  /seed-operations/firms

Sensor Networks (5) [FLAT]
  └── Dashboard  →  /sensor-networks
  └── Aggregates  →  /sensor-networks/aggregates
  └── Alerts  →  /sensor-networks/alerts
  └── Devices  →  /sensor-networks/devices
  └── Live Data  →  /sensor-networks/live

Soil (6) [FLAT]
  └── Soil Analysis  →  /soil-analysis
  └── Nutrient Dashboard  →  /soil-nutrients
  └── Carbon Tracker  →  /soil-nutrients/carbon
  └── Prescriptions  →  /soil-nutrients/prescriptions
  └── Soil Health  →  /soil-nutrients/soil-health
  └── Soil Tests  →  /soil-nutrients/soil-tests

Sustainability (1) [FLAT]
  └── Sustainability  →  /sustainability

Water & Irrigation (8) [FLAT]
  └── Dashboard  →  /water-irrigation
  └── Aquifer Monitor  →  /water-irrigation/aquifer
  └── Water Footprint  →  /water-irrigation/footprint
  └── Soil Moisture  →  /water-irrigation/moisture
  └── Water Balance  →  /water-irrigation/balance
  └── Deficit Irrigation  →  /water-irrigation/deficit
  └── ET Calculator  →  /water-irrigation/et
  └── Irrigation Schedules  →  /water-irrigation/schedules

```

## 2. Proposed hybrid strategy

| Division size | Strategy | Rationale |
|---|---|---|
| ≤ 8 pages | **Flatten** to Division → Page (depth 2) | Few enough pages to scan; no section grouping needed |
| > 8 pages | **Keep sections** but auto-expand the first section on hover/focus | Preserves grouping for large divisions; reduces clicks for the most-used section |

**Divisions > 8 pages (keep sections):** Breeding (22), Genomics (14), Phenotyping (13), Seed Bank (12), Field (10), Seed Operations (9), Earth Systems (8 → borderline, keep sections).

**Divisions ≤ 8 pages (flatten):** all others (AI, Administration, Crop Intelligence, Crop Protection, Germplasm, Home, Knowledge, Sensor Networks, Soil, Sustainability, Trials, Water & Irrigation, Space Research, Sun-Earth Systems, Commercial, etc.)

## 3. Implementation steps (in order)

### Step 1: Add `flatten` flag to Division type
- **File:** `src/platform/workspace/types.ts`
- **Change:** Add `flatten?: boolean` to `Division` interface.
- **Risk:** Low. Additive type change.

### Step 2: Set `flatten` in `getNavigableDivisions()`
- **File:** `src/platform/workspace/divisions.ts`
- **Change:** After building divisions, set `flatten = (totalPageCount <= 8)` on each.
- **Risk:** Low. Data change only.

### Step 3: Update `ShellSidebar.tsx`
- **File:** `src/app/shell/ShellSidebar.tsx`
- **Change:** When `activeDivision.flatten` is true, render pages directly (no section header). When false, keep current section rendering but auto-expand first section.
- **Risk:** Medium. Core nav component. Needs visual testing.

### Step 4: Update `Breadcrumbs.tsx`
- **File:** `src/shared/ui/Breadcrumbs.tsx`
- **Change:** When flattened, breadcrumb path is `Division > Page` (skip section). When not flattened, keep `Division > Section > Page`.
- **Risk:** Medium. Breadcrumb logic.

### Step 5: Update `DivisionNavigation.tsx`
- **File:** `src/app/shell/DivisionNavigation.tsx`
- **Change:** Handle flattened divisions (no section level).
- **Risk:** Medium.

### Step 6: Update `ContextualTabs.tsx`
- **File:** `src/platform/workspace/ContextualTabs.tsx`
- **Change:** Adapt to flat structure.
- **Risk:** Low-Medium.

### Step 7: Update `navigation-derived.ts`
- **File:** `src/platform/workspace/navigation-derived.ts`
- **Change:** Flatten derived routes for small divisions.
- **Risk:** Low.

### Step 8: Update `routeDiscovery.ts`
- **File:** `src/platform/workspace/routeDiscovery.ts`
- **Change:** Already uses flat route list; no change needed.
- **Risk:** None.

### Step 9: Update `Mahasarthi*.tsx`
- **Files:** `Mahasarthi.tsx`, `MahasarthiNav.tsx`, `MahasarthiBreadcrumbs.tsx`, `MahasarthiDock.tsx`
- **Change:** Handle flattened divisions.
- **Risk:** Medium-High. Multiple components.

### Step 10: Update tests
- **Files:** `shellNavigationResolver.test.ts`, `BijMantraDesktop.test.tsx`, `shellRouteVisitRecorder.test.ts`, `divisionNavigationProjection.test.ts`, `MahasarthiBreadcrumbs.test.tsx`, `MahasarthiStrata.test.tsx`, `workspaceRouteCoverage.test.ts`, `routeAccessibility.test.ts`
- **Change:** Update expectations to match flattened structure.
- **Risk:** Medium. Tests may need significant updates.

### Step 11: Regenerate route manifest
- **Command:** `npm run generate:routes` (or equivalent)
- **Risk:** Low.

### Step 12: Visual verification
- Check all 19 divisions render correctly.
- Check navigation, breadcrumbs, sidebar collapse/expand.
- Check mobile responsive.

## 4. Potential pitfalls

1. **Test breakage:** Many tests assert on section-level navigation. Flattening changes the DOM structure, so tests checking `getByRole('button', { name: 'Soil' })` etc. may need updates. **Mitigation:** Run tests after each step; update incrementally.

2. **Breadcrumbs depth:** Breadcrumbs currently show `Division > Section > Page`. Flattening changes this to `Division > Page`. Any code relying on 3-level breadcrumbs (e.g., `MahasarthiBreadcrumbs`) needs updating.

3. **Active state detection:** `isShellNavItemActive` and `resolveShellNavPath` logic may assume sections. Need to verify they work with flat items.

4. **Division with no sections:** Some divisions already have no sections (fallback single section). Flattening these is a no-op. Need to handle both cases.

5. **Quick-access defaults:** 37 quick-access defaults are at specific paths. Flattening shouldn't break these (paths unchanged), but the UI that renders them might.

6. **Route manifest regeneration:** The manifest is generated from `createAppRoutes()` and `getNavigableDivisions()`. Flattening changes the navigation structure but not the routes themselves. The manifest's `strataDestinations` depth field would change from 3 to 2 for flattened divisions.

7. **Mahasarthi (AI assistant):** Uses division/section context for navigation suggestions. Flattening changes the context. Need to update `useMahasarthiNavigation`.

8. **Onboarding tour:** `OnboardingTour.tsx` and `OnboardingWizard.tsx` reference specific routes. Flattening doesn't change routes, only nav structure. Should be fine but verify.

9. **Performance:** Flattening large divisions (>8 pages) is NOT done (Option C keeps sections). So no performance concern for large divisions. Small divisions (≤8) are already small.

10. **TypeScript types:** `DivisionSection` and `DivisionNavItem` types. Flattening small divisions means their `sections` array becomes a single section with all items, OR we add a `flatten` flag. The hybrid approach (keep sections, add flatten flag) is less invasive than restructuring data.

## 5. Recommended implementation approach (least invasive)

Instead of restructuring the data model, add a `flatten: boolean` flag to `Division`:
- `flatten = true` for divisions with ≤8 total pages.
- Nav components check `division.flatten` and render flat (no section headers) when true.
- Large divisions keep their existing section rendering (no change).
- This minimizes code changes and risk.

## 6. Rollback plan

If flattening causes regressions:
1. Revert the `flatten` flag (set all to false).
2. Nav components fall back to section rendering (existing behavior).
3. No route changes, so URLs are unaffected.

## 7. Verification checklist

- [ ] `npm run typecheck` passes (0 our-code errors)
- [ ] `npm run build` succeeds
- [ ] All existing tests pass (or updated expectations documented)
- [ ] Visual check: all 19 divisions render correctly
- [ ] Navigation works: click division → see pages
- [ ] Breadcrumbs correct for both flat and sectioned divisions
- [ ] Mobile responsive
- [ ] No console errors in browser

## 8. Decision

**Option C (Hybrid)** recommended. Proceed with implementation? (Yes/No)

> If Yes, I'll implement steps 1-12 autonomously, committing after each major step.
