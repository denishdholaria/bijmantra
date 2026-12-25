# Frontend UI Route Map (AUM)

> Historical inventory. [ADR-010](../../bijmantraOrg/.ai/decisions/ADR-010-research-seed-lots-in-seed-bank.md) supersedes the old research lot placement. See the [current route manifest](route-manifest.json) and [bookmark mapping](../docs/SEED-LOT-TERMINOLOGY-AND-OWNERSHIP-PLAN.md#07-c--register-one-route-per-screen-and-keep-bookmarks).

> **Source:** `route-manifest.json` — 417 registered route patterns, 0 duplicates.
> **Generated:** 2026-10-19. **Path:** `aumaatikaaya/aum-frontend/`

---

## 1. Summary

| Metric | Value |
|---|---|
| Total registered routes | 417 |
| Duplicate route patterns | 0 |
| Visible divisions | 18 |
| Strata destinations | 150 (146 clickable, 4 disabled roadmap) |
| Strata destinations at depth 3 | 141 |
| Route-only patterns (not linked from STRATA) | 271 |
| Quick-access defaults | 37 |
| Roadmap divisions with registered routes | 2 / 8 |
| Aggregate (hidden) divisions | 3 (`plant-breeding`, `field-research`, `plant-sciences`) |
| Duplicate destination copies from aggregates | 26 |

**Top-level route groups (by count):**

| Group | Routes | Notes |
|---|---|---|
| `agronomy` | 10 | CRUD-heavy (crops/fields/practices/seasons/soil-profiles) |
| `seed-bank` | 16 | |
| `seed-operations` | 17 | **Duplicate of `seed-ops`** |
| `seed-ops` | 17 | **Duplicate of `seed-operations`** |
| `earth-systems` | 8 | |
| `commercial` | 5 | |
| `sensor-networks` | 7 | |
| `plant-vision` | 6 | |
| `crop-intelligence` | 5 | |
| `crop-protection` | 5 | |
| `soil-nutrients` | 5 | |
| `reevu` | 3 | AI assistant (cases, selection-evidence, trial-observations) |
| `space-research` | 4 | |
| `sun-earth-systems` | 4 | |
| `vision` | 4 | Overlaps `ai-vision`, `plant-vision` |
| `water-irrigation` | 4 | |
| (all other 100+ groups) | 1 each | Long tail of single-page routes |

---

## 2. Full Route Tree (depth 2)

```
routes/  (417)
├── abiotic-stress/  (1)
├── about/  (1)
├── activity/  (1)
├── admin/  (1)
│   └── dashboard/  (1)
├── advanced-reports/  (1)
├── agronomy/  (10)
│   ├── crops/  (2)
│   │   ├── :id/  (1)
│   │   └── new/  (1)
│   ├── fields/  (2)
│   │   ├── :id/  (1)
│   │   └── new/  (1)
│   ├── practices/  (2)
│   │   ├── :id/  (1)
│   │   └── new/  (1)
│   ├── seasons/  (2)
│   │   ├── :id/  (1)
│   │   └── new/  (1)
│   └── soil-profiles/  (2)
│       ├── :id/  (1)
│       └── new/  (1)
├── ai-assistant/  (1)
├── ai-diagnostics/  (1)
├── ai-settings/  (1)
├── ai-vision/  (3)
│   ├── datasets/  (1)
│   ├── registry/  (1)
│   └── training/  (1)
├── allelematrix/  (1)
├── analysis/  (4)
│   ├── breeding-simulator/  (1)
│   ├── mixed-model/  (1)
│   ├── pedigree-viewer/  (1)
│   └── structure/  (1)
├── analytics/  (1)
├── apex-analytics/  (1)
├── api-explorer/  (1)
├── attributevalues/  (1)
├── auditlog/  (1)
├── backup/  (1)
├── barcode/  (1)
├── batch-operations/  (1)
├── bioinformatics/  (1)
├── blockchain/  (1)
├── breeding-goals/  (1)
├── breeding-history/  (1)
├── breeding-simulator/  (1)
├── breeding-value-calculator/  (1)
├── breeding-values/  (1)
├── calculator/  (1)
├── calls/  (1)
├── callsets/  (1)
├── chrome-ai/  (1)
├── collaboration/  (1)
├── collections/  (1)
├── commercial/  (5)
│   ├── dashboard/  (1)
│   ├── dus/  (2)
│   │   ├── crops/  (1)
│   │   └── trials/  (1)
│   ├── dus-crops/  (1)
│   └── dus-trials/  (1)
│       └── :id/  (1)
├── comparison/  (1)
├── compliance/  (1)
├── contact/  (1)
├── cost-analysis/  (1)
├── crop-calendar/  (1)
├── crop-health/  (1)
├── crop-intelligence/  (5)
│   ├── crop-calendar/  (1)
│   ├── crop-suitability/  (1)
│   ├── dashboard/  (1)
│   ├── gdd-tracker/  (1)
│   └── yield-prediction/  (1)
├── crop-protection/  (5)
│   ├── dashboard/  (1)
│   ├── disease-risk-forecast/  (1)
│   ├── ipm-strategies/  (1)
│   ├── pest-observations/  (1)
│   └── spray-applications/  (1)
├── crops/  (1)
├── cross-prediction/  (1)
├── crosses/  (2)
│   ├── :id/  (1)
│   └── new/  (1)
├── crossingplanner/  (1)
├── crossingprojects/  (1)
├── dashboard/  (1)
├── data/  (1)
│   └── federated-assets/  (1)
├── data-dictionary/  (1)
├── data-sync/  (1)
├── data-validation/  (1)
├── dataquality/  (1)
├── design-preview/  (1)
├── devguru/  (1)
├── disease-atlas/  (1)
├── disease-resistance/  (1)
├── doubled-haploid/  (1)
├── drones/  (1)
├── earth-systems/  (8)
│   ├── climate/  (1)
│   ├── drought/  (1)
│   ├── gdd/  (1)
│   ├── inputs/  (1)
│   ├── irrigation/  (1)
│   ├── map/  (1)
│   ├── soil/  (1)
│   └── weather/  (1)
├── environment-monitor/  (1)
├── events/  (1)
├── experiment-designer/  (1)
├── export-templates/  (1)
├── faq/  (1)
├── feedback/  (1)
├── fertilizer/  (1)
├── field/  (3)
│   ├── dashboard/  (1)
│   ├── scan/  (1)
│   └── sync/  (1)
├── field-map/  (1)
├── field-planning/  (1)
├── field-scanner/  (1)
├── fieldbook/  (1)
├── fieldlayout/  (1)
├── gateway/  (1)
├── genebank/  (1)
├── genetic-correlation/  (1)
├── genetic-diversity/  (1)
├── genetic-gain-calculator/  (1)
├── genetic-gain-tracker/  (1)
├── genetic-map/  (1)
├── geneticgain/  (1)
├── genomemaps/  (1)
├── genomic-selection/  (1)
├── germplasm/  (2)
│   ├── :germplasmDbId/  (1)
│   │   └── edit/  (1)
│   └── new/  (1)
├── germplasm-collection/  (1)
├── germplasm-comparison/  (1)
├── germplasm-passport/  (1)
├── germplasm-search/  (1)
├── germplasmattributes/  (1)
├── glossary/  (1)
├── growth-tracker/  (1)
├── gxe-interaction/  (1)
├── haplotype-analysis/  (1)
├── harvest/  (1)
├── harvest-log/  (1)
├── harvest-management/  (1)
├── help/  (1)
│   └── docs/  (1)
├── images/  (1)
├── import-export/  (1)
├── insights/  (1)
├── inspiration/  (1)
├── integrations/  (1)
├── inventory/  (1)
├── iot-sensors/  (1)
├── irrigation/  (1)
├── keyboard-shortcuts/  (1)
├── knowledge/  (3)
│   ├── forums/  (1)
│   ├── research-assets/  (1)
│   └── training/  (1)
├── knowledge-graph/  (1)
├── labels/  (1)
├── languages/  (1)
├── linkage-disequilibrium/  (1)
├── lists/  (1)
│   └── :id/  (1)
├── locations/  (2)
│   ├── :locationDbId/  (1)
│   │   └── edit/  (1)
│   └── new/  (1)
├── login/  (1)
├── marker-assisted-selection/  (1)
├── markerpositions/  (1)
├── markers/  (1)
├── market-analysis/  (1)
├── mobile-app/  (1)
├── molecular-breeding/  (1)
├── notification-center/  (1)
├── notifications/  (1)
├── nursery/  (1)
├── observations/  (1)
│   └── collect/  (1)
├── observationunits/  (1)
│   └── new/  (1)
├── offline/  (1)
├── ontologies/  (1)
├── outer-rims/  (1)
├── parent-selection/  (1)
├── parentage-analysis/  (1)
├── pedigree/  (1)
├── pedigree-3d/  (1)
├── pedigree-analysis/  (1)
├── people/  (2)
│   ├── :id/  (1)
│   │   └── edit/  (1)
│   └── new/  (1)
├── performance-ranking/  (1)
├── pest-monitor/  (1)
├── phenology/  (1)
├── phenomic-selection/  (1)
├── phenomic-upload/  (1)
├── phenotype-analysis/  (1)
├── pipeline/  (1)
├── plannedcrosses/  (1)
├── plant-sciences/  (1)
├── plant-vision/  (6)
│   ├── annotate/  (1)
│   │   └── :datasetId/  (1)
│   ├── datasets/  (1)
│   ├── inference/  (1)
│   ├── models/  (1)
│   ├── strategy/  (1)
│   └── training/  (1)
├── plates/  (1)
├── plot-history/  (1)
├── population-genetics/  (1)
├── pretext-demo/  (1)
├── privacy/  (1)
├── profile/  (1)
├── progeny/  (1)
├── programs/  (2)
│   ├── :programDbId/  (1)
│   │   └── edit/  (1)
│   └── new/  (1)
├── protocols/  (1)
├── publications/  (1)
├── qtl-mapping/  (1)
├── quick-entry/  (1)
├── quick-guide/  (1)
├── reeva/  (1)
├── reevu/  (3)
│   ├── cases/  (1)
│   │   └── :caseId/  (1)
│   ├── selection-evidence/  (1)
│   └── trial-observations/  (1)
├── references/  (1)
├── reports/  (1)
├── resource-allocation/  (1)
├── resource-calendar/  (1)
├── sample-tracking/  (1)
├── samples/  (2)
│   ├── :id/  (1)
│   │   └── edit/  (1)
│   └── new/  (1)
├── scales/  (1)
├── scanner/  (1)
├── search/  (1)
├── season-planning/  (1)
├── seasons/  (1)
├── security/  (1)
├── seed-bank/  (16)
│   ├── accessions/  (2)
│   │   ├── :id/  (1)
│   │   └── new/  (1)
│   ├── conservation/  (1)
│   ├── dashboard/  (1)
│   ├── exchange/  (1)
│   ├── grin/  (1)
│   ├── grin-search/  (1)
│   ├── inventory/  (1)
│   ├── mcpd/  (1)
│   ├── monitoring/  (1)
│   ├── mta/  (1)
│   ├── offline/  (1)
│   ├── regeneration/  (1)
│   ├── taxonomy/  (1)
│   ├── vault/  (1)
│   └── viability/  (1)
├── seed-operations/  (17)
│   ├── agreements/  (1)
│   ├── alerts/  (1)
│   ├── batches/  (1)
│   ├── certificates/  (1)
│   ├── dashboard/  (1)
│   ├── dispatch/  (1)
│   ├── dispatch-history/  (1)
│   ├── firms/  (1)
│   ├── lineage/  (1)
│   ├── lots/  (1)
│   ├── quality-gate/  (1)
│   ├── samples/  (1)
│   ├── stages/  (1)
│   ├── testing/  (1)
│   ├── track/  (1)
│   ├── varieties/  (1)
│   └── warehouse/  (1)
├── seed-ops/  (17)
│   ├── agreements/  (1)
│   ├── alerts/  (1)
│   ├── batches/  (1)
│   ├── certificates/  (1)
│   ├── dashboard/  (1)
│   ├── dispatch/  (1)
│   ├── dispatch-history/  (1)
│   ├── firms/  (1)
│   ├── lineage/  (1)
│   ├── lots/  (1)
│   ├── quality-gate/  (1)
│   ├── samples/  (1)
│   ├── stages/  (1)
│   ├── testing/  (1)
│   ├── track/  (1)
│   ├── varieties/  (1)
│   └── warehouse/  (1)
├── seedlots/  (2)
│   ├── :id/  (1)
│   │   └── edit/  (1)
│   └── new/  (1)
├── seedrequest/  (1)
├── selection-decision/  (1)
├── selection-index-calculator/  (1)
├── selectionindex/  (1)
├── selections/  (2)
│   ├── :id/  (1)
│   └── new/  (1)
├── sensor-networks/  (7)
│   ├── aggregates/  (1)
│   ├── alerts/  (1)
│   ├── dashboard/  (1)
│   ├── devices/  (1)
│   ├── environment-link/  (1)
│   ├── live/  (1)
│   └── telemetry/  (1)
├── serverinfo/  (1)
├── settings/  (1)
├── soil/  (1)
├── soil-analysis/  (1)
├── soil-nutrients/  (5)
│   ├── carbon/  (1)
│   ├── dashboard/  (1)
│   ├── prescriptions/  (1)
│   ├── soil-health/  (1)
│   └── soil-tests/  (1)
├── space-research/  (4)
│   ├── crops/  (1)
│   ├── dashboard/  (1)
│   ├── life-support/  (1)
│   └── radiation/  (1)
├── spatial-analysis/  (1)
├── speed-breeding/  (1)
├── stability-analysis/  (1)
├── stakeholders/  (1)
├── statistics/  (1)
├── studies/  (2)
│   ├── :studyDbId/  (1)
│   └── new/  (1)
├── sun-earth-systems/  (4)
│   ├── dashboard/  (1)
│   ├── photoperiod/  (1)
│   ├── solar-activity/  (1)
│   └── uv-index/  (1)
├── sustainability/  (1)
├── system-health/  (1)
├── system-settings/  (1)
├── team-management/  (1)
├── terms/  (1)
├── tips/  (1)
├── traceability/  (1)
├── training/  (1)
├── traits/  (2)
│   ├── :id/  (1)
│   │   └── edit/  (1)
│   └── new/  (1)
├── trial-comparison/  (1)
├── trial-network/  (1)
├── trial-setup/  (1)
├── trial-studies/  (1)
├── trial-summary/  (1)
├── trialdesign/  (1)
├── trialplanning/  (1)
├── trials/  (2)
│   ├── :trialDbId/  (1)
│   └── new/  (1)
├── users/  (1)
├── variables/  (2)
│   ├── :id/  (1)
│   └── setup/  (1)
├── variants/  (1)
│   └── :id/  (1)
├── variantsets/  (1)
├── variety-comparison/  (1)
├── variety-release/  (1)
├── varietycomparison/  (1)
├── veena/  (1)
├── vendororders/  (1)
├── viewer/  (1)
├── vision/  (4)
│   ├── annotate/  (1)
│   │   └── :datasetId/  (1)
│   ├── datasets/  (1)
│   ├── registry/  (1)
│   └── training/  (1)
├── vision-dashboard/  (1)
├── visualization/  (1)
├── wasm-gblup/  (1)
├── wasm-genomics/  (1)
├── wasm-ld/  (1)
├── wasm-popgen/  (1)
├── wasm-selection/  (1)
├── water-irrigation/  (4)
│   ├── balance/  (1)
│   ├── dashboard/  (1)
│   ├── moisture/  (1)
│   └── schedules/  (1)
├── weather/  (1)
│   └── stations/  (1)
├── weather-forecast/  (1)
├── workflows/  (1)
├── yield-predictor/  (1)
└── yieldmap/  (1)
```

---

## 3. Improvement Opportunities (Prioritized)

| # | Issue | Impact | Effort | Recommendation |
|---|---|---|---|---|
| 1 | **Duplicate route trees:** `seed-operations/` (17) and `seed-ops/` (17) are byte-identical | High | Low | Delete one; add redirect from old path |
| 2 | **Fragmented germplasm routes:** 6 namespaces (`germplasm`, `-collection`, `-comparison`, `-passport`, `-search`, `germplasmattributes`) | Medium | Medium | Consolidate under `/germplasm/*` sub-routes |
| 3 | **Inconsistent naming:** run-on lowercase (`attributevalues`, `dataquality`, `crossingprojects`, `allelematrix`, `genomemaps`, `markerpositions`, `plannedcrosses`, `observationunits`, `vendororders`) vs kebab-case elsewhere | Medium | Low | Bulk rename to kebab-case; add redirects |
| 4 | **Typo duplicate:** `reeva/` (1) vs `reevu/` (3) | Low | Low | Remove `reeva/`, redirect to `reevu/` |
| 5 | **Overlapping AI namespaces:** `ai-assistant`, `ai-diagnostics`, `ai-settings`, `ai-vision`, `plant-vision`, `vision`, `vision-dashboard`, `chrome-ai` (8 surfaces) | High | Medium | Consolidate under `/ai/*` with tabs |
| 6 | **Overlapping harvest/soil/water:** `harvest`/`harvest-log`/`harvest-management`; `soil`/`soil-analysis`/`soil-nutrients`; `water-irrigation`/`irrigation` | Medium | Medium | Merge into single capability route with sub-tabs |
| 7 | **Deep flat lists:** `seed-operations/*` (17), `seed-bank/*` (16), `sensor-networks/*` (7), `earth-systems/*` (8) — 15+ siblings hurt discoverability | Medium | Medium | Group into sub-sections (e.g., `/seed-operations/logistics/*`) |
| 8 | **271 route-only patterns** not linked from STRATA navigation | Medium | High | Audit: promote linked ones, remove dead ones |
| 9 | **Strata depth:** 141 destinations at depth 3 — navigation too deep | Medium | Medium | Flatten frequent paths to depth 2 |
| 10 | **Hidden aggregate divisions** (`plant-breeding`, `field-research`, `plant-sciences`) still register routes → 26 duplicate destination copies | Low | Low | Remove routes or redirect to canonical capability routes |
| 11 | **Legacy workspace feature** (parked experiment) leaks routes (`outer-rims`, `Mahasarthi`) | Low | Low | Gate behind feature flag or remove |
| 12 | **Missing canonical entry points:** no single `/dashboard` hub per capability; inconsistent (`/dashboard` vs root) | Medium | Medium | Standardize on one entry route per capability |

### Quick wins (low effort, high impact)
- **#1** Delete duplicate `seed-operations` (or `seed-ops`) route tree + redirect.
- **#3** Bulk-rename run-on routes to kebab-case.
- **#4** Remove `reeva/` typo route.
- **#10** Remove aggregate division route registrations.

### Medium effort
- **#5** Consolidate 8 AI surfaces under `/ai/*`.
- **#2** Consolidate 6 germplasm namespaces.
- **#6** Merge harvest/soil/water route families.

### High effort (defer)
- **#8** Audit 271 route-only patterns.
- **#7 / #9** Restructure deep navigation.

---

## 4. Notes

- Counts in parens = number of leaf routes under that group.
- `:id`, `:germplasmDbId`, `:trialDbId`, `:studyDbId`, `:locationDbId`, `:programDbId`, `:caseId`, `:datasetId` are dynamic (parameterized) route templates, not literal URLs.
- Full literal route list available in `route-manifest.json` → `.routes[]`.

---

## 5. Navigation (STRATA) — Visible Divisions (19)

These are the divisions linked in the STRATA navigation menu (150 destinations, 146 clickable, 4 disabled roadmap):

| Division | Section examples |
|---|---|
| AI | (AI assistant surfaces) |
| Administration | dashboard, users, settings, integrations |
| Breeding | programs, trials, crosses, breeding goals/history |
| Crop Intelligence | crop calendar, suitability, GDD, yield prediction |
| Crop Protection | dashboard, disease risk, IPM, pest observations, spray |
| Field | dashboard, scan, sync, field map/planning/scanner/book/layout |
| Genomics | bioinformatics, genetic gain, QTL, population genetics |
| Genotyping | samples, variants, call sets, plates, allele matrix |
| Germplasm | germplasm CRUD, comparison, passport, search, attributes |
| Home | landing |
| Knowledge | forums, research assets, training |
| Phenotyping | traits, observations, observation units, ontologies |
| Seed Bank | accessions, conservation, exchange, inventory, vault, viability, taxonomy, regeneration |
| Seed Operations | agreements, batches, certificates, dispatch, firms, lineage, lots, quality-gate, samples, stages, testing, track, varieties, warehouse |
| Sensor Networks | aggregates, alerts, dashboard, devices, environment-link, live, telemetry |
| Soil | soil analysis, health, tests, carbon, prescriptions |
| Sustainability | sustainability |
| Trials | design, network, planning, studies, summary, comparison |
| Water & Irrigation | balance, dashboard, moisture, schedules |

## 6. Aggregate (Hidden) Divisions (3)

These are umbrella/legacy aggregates omitted from visible navigation but still registering routes (26 duplicate destination copies):

| Division | Copied destinations (examples) |
|---|---|
| `plant-breeding` | Germplasm, Compare, Passport, Programs, Trials, Crosses, Cross Planning, Trial Design/Network/Summary, Traits, Observations |
| `field-research` | Field Map/Book/Planning, Soil Analysis/Health, Crop Health, Yield Predictor |
| `plant-sciences` | Programs, Trials, Germplasm, Locations, Traits, Observations, Events |

> Recommendation: remove or redirect these aggregate route registrations to their canonical owners.

## 7. Redirect Routes (5)

| Path | Element |
|---|---|
| `/veena` | Navigate |
| `/reeva` | Navigate (typo of `/reevu`) |
| `/ai-assistant` | Navigate |
| `/notifications` | Navigate |
| `/vision-dashboard` | Navigate |

## 8. Roadmap Divisions (8, planned — only 2 have registered routes)

| Division | Has registered routes? |
|---|---|
| `water-irrigation` | yes |
| `market-economics` | no |
| `sustainability` | no |
| `farm-operations` | no |
| `robotics-automation` | no |
| `post-harvest` | no |
| `livestock` | no |
| `aquaculture` | no |

Plus 52 `roadmapReferences` (catalog-only planned pages; only 3 match registered routes).

## 9. Route-only Patterns (271)

Registered routes not directly linked from STRATA — may be detail, action, alias, or utility routes. Not presumed dead; needs audit. Examples: `/programs/:programDbId/edit`, `/trials/:trialDbId/new`, `/germplasm/:germplasmDbId/edit`, `/locations/:locationDbId/edit`, `/people/:id/edit`, `/samples/:id/edit`, `/studies/:studyDbId`, `/seedlots/:id/edit`, `/traits/:id/edit`, `/variables/:id`, `/variants/:id`, `/crosses/:id`, `/selections/:id`, `/observationunits/new`, `/variables/setup`, `/help/docs`.

## 10. Navigation Depth

- Strata destinations at depth 1: 1
- Strata destinations at depth 2: 8
- Strata destinations at depth 3: 141

Most navigation is 3 levels deep — consider flattening frequent paths to depth 2.
