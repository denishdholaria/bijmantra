# STRATA Menu Route Map (AUM Frontend)

> Historical inventory. [ADR-010](../../bijmantraOrg/.ai/decisions/ADR-010-research-seed-lots-in-seed-bank.md) supersedes the old research lot placement. See the [current route manifest](route-manifest.json) and [bookmark mapping](../docs/SEED-LOT-TERMINOLOGY-AND-OWNERSHIP-PLAN.md#07-c--register-one-route-per-screen-and-keep-bookmarks).

> **Source:** `route-manifest.json` → `strataDestinations` (150 destinations).
> **Generated:** 2026-10-19. **Path:** `aumaatikaaya/aum-frontend/`

## Summary

| Metric | Value |
|---|---|
| STRATA destinations | 150 |
| Clickable (available + registered) | 141 |
| Preview (registered, not yet available) | 5 |
| Roadmap-disabled (planned, no route) | 4 |
| Destinations at depth 3 | 141 |
| Destinations at depth 2 | 8 |
| Destinations at depth 1 | 1 |
| Visible divisions | 19 |
| Aggregate (hidden) divisions | 3 |
| Roadmap divisions | 8 (only 2 with routes) |

---

## Full STRATA Tree

```
STRATA/  (150 destinations)
├── Crop Protection/  (5)
│   └── Crop Protection/  (5)
│       ├── Abiotic Stress  ->  /abiotic-stress
│       ├── Disease Risk  ->  /crop-protection/disease-risk-forecast
│       ├── Pest Observations  ->  /crop-protection/pest-observations
│       ├── Disease Atlas  ->  /disease-atlas
│       └── Disease Resistance  ->  /disease-resistance
├── AI/  (5)
│   └── REEVU/  (5)
│       ├── AI Settings  ->  /ai-settings
│       ├── AI Vision  ->  /ai-vision
│       ├── DevGuru  ->  /devguru
│       ├── Insights  ->  /insights
│       └── REEVU  ->  /reevu
├── Genotyping/  (8)
│   └── Genotyping/  (8)
│       ├── Allele Matrix  ->  /allelematrix
│       ├── Calls  ->  /calls
│       ├── Genome Maps  ->  /genomemaps
│       ├── Plates  ->  /plates
│       ├── References  ->  /references
│       ├── Samples  ->  /samples
│       ├── New Sample  ->  /samples/new
│       └── Variants  ->  /variants
├── Home/  (2)
│   ├── Analytics/  (1)
│   │   └── Analytics  ->  /apex-analytics
│   └── Dashboard/  (1)
│       └── Dashboard  ->  /dashboard
├── Administration/  (7)
│   ├── System/  (3)
│   │   ├── Audit Log  ->  /auditlog
│   │   ├── Offline Mode  ->  /offline
│   │   └── System Health  ->  /system-health
│   └── General/  (4)
│       ├── Profile  ->  /profile
│       ├── Settings  ->  /settings
│       ├── Team  ->  /team-management
│       └── Users  ->  /users
├── Genomics/  (14)
│   ├── Breeding Methods/  (5)
│   │   ├── BLUP Calculator  ->  /breeding-value-calculator
│   │   ├── Breeding Values  ->  /breeding-values
│   │   ├── Doubled Haploid  ->  /doubled-haploid
│   │   ├── Genomic Selection  ->  /genomic-selection
│   │   └── Speed Breeding  ->  /speed-breeding
│   ├── Genomics/  (6)
│   │   ├── Genetic Diversity  ->  /genetic-diversity
│   │   ├── Haplotypes  ->  /haplotype-analysis
│   │   ├── LD Analysis  ->  /linkage-disequilibrium
│   │   ├── Molecular Breeding  ->  /molecular-breeding
│   │   ├── Parentage  ->  /parentage-analysis
│   │   └── Population Genetics  ->  /population-genetics
│   └── Multi-Env Analysis/  (3)
│       ├── G×E Interaction  ->  /gxe-interaction
│       ├── Marker-Assisted Selection  ->  /marker-assisted-selection
│       └── QTL Mapping  ->  /qtl-mapping
├── Phenotyping/  (13)
│   └── Phenotyping/  (13)
│       ├── Comparison  ->  /comparison
│       ├── Data Quality  ->  /dataquality
│       ├── Events  ->  /events
│       ├── Images  ->  /images
│       ├── Observations  ->  /observations
│       ├── Collect Data  ->  /observations/collect
│       ├── Observation Units  ->  /observationunits
│       ├── Ontologies  ->  /ontologies
│       ├── Phenomic Selection  ->  /phenomic-selection
│       ├── Phenomic Upload  ->  /phenomic-upload
│       ├── Phenotype Analysis  ->  /phenotype-analysis
│       ├── Scales  ->  /scales
│       └── Traits  ->  /traits
├── Crop Intelligence/  (5)
│   └── Crop Intelligence/  (5)
│       ├── Crop Health  ->  /crop-health
│       ├── Crop Suitability  ->  /crop-intelligence/crop-suitability
│       ├── GDD Tracker  ->  /crop-intelligence/gdd-tracker
│       ├── Fertilizer Calculator  ->  /fertilizer
│       └── Yield Predictor  ->  /yield-predictor
├── Breeding/  (22)
│   ├── Selection/  (9)
│   │   ├── Cross Prediction  ->  /cross-prediction
│   │   ├── Gain Calculator  ->  /genetic-gain-calculator
│   │   ├── Gain Tracker  ->  /genetic-gain-tracker
│   │   ├── Genetic Gain  ->  /geneticgain
│   │   ├── Parent Selection  ->  /parent-selection
│   │   ├── Rankings  ->  /performance-ranking
│   │   ├── Selection Decision  ->  /selection-decision
│   │   ├── Index Calculator  ->  /selection-index-calculator
│   │   └── Selection Index  ->  /selectionindex
│   ├── Crossing/  (7)
│   │   ├── Crosses  ->  /crosses
│   │   ├── Cross Planning  ->  /crossingplanner
│   │   ├── Crossing Projects  ->  /crossingprojects
│   │   ├── Pedigree  ->  /pedigree
│   │   ├── 3D Pedigree  ->  /pedigree-3d
│   │   ├── Planned Crosses  ->  /plannedcrosses
│   │   └── Progeny  ->  /progeny
│   └── Breeding/  (6)
│       ├── Locations  ->  /locations
│       ├── Pipeline  ->  /pipeline
│       ├── Programs  ->  /programs
│       ├── Seasons  ->  /seasons
│       ├── Studies  ->  /studies
│       └── Trials  ->  /trials
├── Knowledge/  (6)
│   ├── Federated Assets/  (1)
│   │   └── Federated Assets  ->  /data/federated-assets
│   ├── Glossary/  (1)
│   │   └── Glossary  ->  /glossary
│   ├── Help Center/  (1)
│   │   └── Help Center  ->  /help
│   ├── Knowledge Graph/  (1)
│   │   └── Knowledge Graph  ->  /knowledge-graph
│   ├── Research Assets/  (1)
│   │   └── Research Assets  ->  /knowledge/research-assets
│   └── Training Hub/  (1)
│       └── Training Hub  ->  /knowledge/training
├── Trials/  (6)
│   └── Trials/  (6)
│       ├── Experiment Designer  ->  /experiment-designer
│       ├── Stability Analysis  ->  /stability-analysis
│       ├── Trial Network  ->  /trial-network
│       ├── Trial Summary  ->  /trial-summary
│       ├── Trial Design  ->  /trialdesign
│       └── Trial Planning  ->  /trialplanning
├── Field/  (10)
│   └── Field Ops/  (10)
│       ├── Field Map  ->  /field-map
│       ├── Field Planning  ->  /field-planning
│       ├── Field Scanner  ->  /field-scanner
│       ├── Field Book  ->  /fieldbook
│       ├── Field Layout  ->  /fieldlayout
│       ├── Harvest Log  ->  /harvest-log
│       ├── Labels  ->  /labels
│       ├── Nursery  ->  /nursery
│       ├── Plot History  ->  /plot-history
│       └── Yield Map  ->  /yieldmap
├── Germplasm/  (6)
│   └── Germplasm/  (6)
│       ├── Germplasm  ->  /germplasm
│       ├── Collection  ->  /germplasm-collection
│       ├── Compare  ->  /germplasm-comparison
│       ├── Passport  ->  /germplasm-passport
│       ├── Search  ->  /germplasm-search
│       └── New Accession  ->  /germplasm/new
├── Seed Bank/  (12)
│   ├── Overview/  (4)
│   │   ├── Dashboard  ->  /seed-bank
│   │   ├── Vault Monitoring  ->  /seed-bank/monitoring
│   │   ├── Offline Data Entry  ->  /seed-bank/offline
│   │   └── Vault Management  ->  /seed-bank/vault
│   ├── Accession Search/  (2)
│   │   ├── Accession Search  ->  /seed-bank/accessions
│   │   └── Register New  ->  /seed-bank/accessions/new
│   ├── Conservation/  (3)
│   │   ├── Conservation Status  ->  /seed-bank/conservation
│   │   ├── Regeneration Planning  ->  /seed-bank/regeneration
│   │   └── Viability Testing  ->  /seed-bank/viability
│   └── Exchange/  (3)
│       ├── Germplasm Exchange  ->  /seed-bank/exchange
│       ├── MCPD Exchange  ->  /seed-bank/mcpd
│       └── MTA Management  ->  /seed-bank/mta
├── Seed Operations/  (9)
│   ├── Inventory/  (3)
│   │   ├── Alerts  ->  /seed-operations/alerts
│   │   ├── Seed Lots  ->  /seed-operations/lots
│   │   └── Warehouse  ->  /seed-operations/warehouse
│   ├── Lab Testing/  (3)
│   │   ├── Certificates  ->  /seed-operations/certificates
│   │   ├── Samples  ->  /seed-operations/samples
│   │   └── Tests  ->  /seed-operations/testing
│   └── Dispatch/  (3)
│       ├── Create Dispatch  ->  /seed-operations/dispatch
│       ├── History  ->  /seed-operations/dispatch-history
│       └── Firms  ->  /seed-operations/firms
├── Sensor Networks/  (5)
│   └── Sensor Networks/  (5)
│       ├── Dashboard  ->  /sensor-networks
│       ├── Aggregates  ->  /sensor-networks/aggregates
│       ├── Alerts  ->  /sensor-networks/alerts
│       ├── Devices  ->  /sensor-networks/devices
│       └── Live Data  ->  /sensor-networks/live
├── Soil/  (6)
│   └── Soil & Nutrients/  (6)
│       ├── Soil Analysis  ->  /soil-analysis
│       ├── Nutrient Dashboard  ->  /soil-nutrients
│       ├── Carbon Tracker  ->  /soil-nutrients/carbon
│       ├── Prescriptions  ->  /soil-nutrients/prescriptions
│       ├── Soil Health  ->  /soil-nutrients/soil-health
│       └── Soil Tests  ->  /soil-nutrients/soil-tests
├── Sustainability/  (1)
│   └── Roadmap Preview/  (1)
│       └── Sustainability  ->  /sustainability  [preview/registered]
└── Water & Irrigation/  (8)
    ├── Overview/  (1)
    │   └── Dashboard  ->  /water-irrigation  [preview/registered]
    ├── Monitoring/  (3)
    │   ├── Aquifer Monitor  ->  /water-irrigation/aquifer  [roadmap-disabled/planned]
    │   ├── Water Footprint  ->  /water-irrigation/footprint  [roadmap-disabled/planned]
    │   └── Soil Moisture  ->  /water-irrigation/moisture  [preview/registered]
    └── Irrigation/  (4)
        ├── Water Balance  ->  /water-irrigation/balance  [preview/registered]
        ├── Deficit Irrigation  ->  /water-irrigation/deficit  [roadmap-disabled/planned]
        ├── ET Calculator  ->  /water-irrigation/et  [roadmap-disabled/planned]
        └── Irrigation Schedules  ->  /water-irrigation/schedules  [preview/registered]
```

---

## Faults Found

### 1. Duplicate route trees (High)
- `seed-operations/` (17) and `seed-ops/` (17) are byte-identical in structure. One is dead weight.
- `seed-bank/` (16) overlaps heavily with germplasm/seed-lot flows.

### 2. Typo route (Low)
- `reeva/` (1) vs `reevu/` (3) — `reeva` is a typo; redirect or remove.

### 3. Overlapping AI namespaces (High)
- 8 AI surfaces: `ai-assistant`, `ai-diagnostics`, `ai-settings`, `ai-vision`, `plant-vision`, `vision`, `vision-dashboard`, `chrome-ai`. Consolidate under `/ai/*`.

### 4. Overlapping capability routes (Medium)
- `harvest` / `harvest-log` / `harvest-management`
- `soil` / `soil-analysis` / `soil-nutrients`
- `water-irrigation` / `irrigation`
- `germplasm` / `germplasm-collection` / `germplasm-comparison` / `germplasm-passport` / `germplasm-search` / `germplasmattributes` (6 namespaces)

### 5. Inconsistent naming (Medium)
- Run-on lowercase: `attributevalues`, `dataquality`, `crossingprojects`, `allelematrix`, `genomemaps`, `markerpositions`, `plannedcrosses`, `observationunits`, `vendororders` vs kebab-case elsewhere.

### 6. Deep nesting (Medium)
- 141 of 150 destinations are at depth 3. Navigation is too deep; flatten frequent paths to depth 2.
- Flat lists of 15+ siblings (`seed-operations`, `seed-bank`) hurt discoverability.

### 7. Hidden aggregate divisions leaking routes (Low)
- `plant-breeding`, `field-research`, `plant-sciences` are omitted from visible navigation but still register 26 duplicate destination copies. Remove or redirect to canonical owners.

### 8. Legacy workspace feature (Low)
- `outer-rims`, `Mahasarthi` routes leak from the parked workspace experiment. Gate behind feature flag or remove.

### 9. Roadmap gaps (Low)
- 8 roadmap divisions, only 2 (`water-irrigation`, and one other) have registered routes.
- 4 roadmap-disabled destinations in Water & Irrigation (aquifer, deficit, ET, footprint) have no route yet.
- 52 roadmap references, only 3 match registered routes.

### 10. Missing canonical entry points (Medium)
- No single `/dashboard` hub per capability; inconsistent (some use `/dashboard`, some use root).
- `help/docs` nested under `/help` instead of top-level `/docs`.

### 11. Redirect routes (Low)
- 5 redirects: `/veena`, `/reeva` (typo of `/reevu`), `/ai-assistant`, `/notifications`, `/vision-dashboard`. `/reeva` typo should be removed.

### 12. Orphaned/unused routes (Medium)
- 271 route-only patterns not linked from STRATA. Audit for removal or linking (e.g. `/programs/:programDbId/edit`, `/trials/:trialDbId/new`).

---

## Recommended next actions

1. **Quick (low effort, high impact):** Delete duplicate `seed-operations`/`seed-ops` tree + redirect; remove `reeva/` typo route; remove aggregate division route registrations.
2. **Medium:** Consolidate AI surfaces under `/ai/*`; merge harvest/soil/water route families; standardize kebab-case naming.
3. **High (defer):** Audit 271 route-only patterns; flatten depth-3 navigation; remove legacy workspace routes.

> Note: Counts in parens = number of leaf destinations under that group. Status tags `[preview/registered]` / `[roadmap-disabled/planned]` indicate non-available items.
