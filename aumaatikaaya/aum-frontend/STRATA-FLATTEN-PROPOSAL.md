# Strata Depth Flattening — Proposal

> **Current:** Division → Section → Page (141 of 150 destinations at depth 3).
> **Proposed:** Division → Page (flatten to depth 2).
> **Impact:** Touches ShellSidebar, Mahasarthi, Breadcrumbs, DivisionNavigation, ContextualTabs, and STRATA navigation data.

---

## 1. Problem

Most destinations require 3 clicks: pick a division, pick a section, pick a page. For a solo dev growing the app, this is friction. Common pages (Crosses, Traits, Observations) should be 1-2 clicks away.

## 2. Proposed structure (flattened, depth 2)

Each division lists its pages directly. Section names become **tags/prefixes** on labels where a division has >1 section, preserving grouping without a click.

# Proposed Flattened Strata Navigation (depth 2)

Current: Division → Section → Page (141 at depth 3).
Proposed: Division → Page (flatten Section into label prefix or drop).

## Proposed structure

### Crop Protection (5 pages)

- Abiotic Stress → `/abiotic-stress`
- Disease Risk → `/crop-protection/disease-risk-forecast`
- Pest Observations → `/crop-protection/pest-observations`
- Disease Atlas → `/disease-atlas`
- Disease Resistance → `/disease-resistance`

### AI (5 pages)

- AI Settings → `/ai-settings`
- AI Vision → `/ai-vision`
- DevGuru → `/devguru`
- Insights → `/insights`
- REEVU → `/reevu`

### Genotyping (8 pages)

- Allele Matrix → `/allelematrix`
- Calls → `/calls`
- Genome Maps → `/genomemaps`
- Plates → `/plates`
- References → `/references`
- Samples → `/samples`
- New Sample → `/samples/new`
- Variants → `/variants`

### Home (2 pages)

- Analytics → `/apex-analytics`  [Analytics]
- Dashboard → `/dashboard`  [Dashboard]

### Administration (7 pages)

- Audit Log → `/auditlog`  [System]
- Offline Mode → `/offline`  [System]
- System Health → `/system-health`  [System]
- Profile → `/profile`  [General]
- Settings → `/settings`  [General]
- Team → `/team-management`  [General]
- Users → `/users`  [General]

### Genomics (14 pages)

- BLUP Calculator → `/breeding-value-calculator`  [Breeding Methods]
- Breeding Values → `/breeding-values`  [Breeding Methods]
- Doubled Haploid → `/doubled-haploid`  [Breeding Methods]
- Genomic Selection → `/genomic-selection`  [Breeding Methods]
- Speed Breeding → `/speed-breeding`  [Breeding Methods]
- Genetic Diversity → `/genetic-diversity`  [Genomics]
- Haplotypes → `/haplotype-analysis`  [Genomics]
- LD Analysis → `/linkage-disequilibrium`  [Genomics]
- Molecular Breeding → `/molecular-breeding`  [Genomics]
- Parentage → `/parentage-analysis`  [Genomics]
- Population Genetics → `/population-genetics`  [Genomics]
- G×E Interaction → `/gxe-interaction`  [Multi-Env Analysis]
- Marker-Assisted Selection → `/marker-assisted-selection`  [Multi-Env Analysis]
- QTL Mapping → `/qtl-mapping`  [Multi-Env Analysis]

### Phenotyping (13 pages)

- Comparison → `/comparison`
- Data Quality → `/dataquality`
- Events → `/events`
- Images → `/images`
- Observations → `/observations`
- Collect Data → `/observations/collect`
- Observation Units → `/observationunits`
- Ontologies → `/ontologies`
- Phenomic Selection → `/phenomic-selection`
- Phenomic Upload → `/phenomic-upload`
- Phenotype Analysis → `/phenotype-analysis`
- Scales → `/scales`
- Traits → `/traits`

### Crop Intelligence (5 pages)

- Crop Health → `/crop-health`
- Crop Suitability → `/crop-intelligence/crop-suitability`
- GDD Tracker → `/crop-intelligence/gdd-tracker`
- Fertilizer Calculator → `/fertilizer`
- Yield Predictor → `/yield-predictor`

### Breeding (22 pages)

- Cross Prediction → `/cross-prediction`  [Selection]
- Gain Calculator → `/genetic-gain-calculator`  [Selection]
- Gain Tracker → `/genetic-gain-tracker`  [Selection]
- Genetic Gain → `/geneticgain`  [Selection]
- Parent Selection → `/parent-selection`  [Selection]
- Rankings → `/performance-ranking`  [Selection]
- Selection Decision → `/selection-decision`  [Selection]
- Index Calculator → `/selection-index-calculator`  [Selection]
- Selection Index → `/selectionindex`  [Selection]
- Crosses → `/crosses`  [Crossing]
- Cross Planning → `/crossingplanner`  [Crossing]
- Crossing Projects → `/crossingprojects`  [Crossing]
- Pedigree → `/pedigree`  [Crossing]
- 3D Pedigree → `/pedigree-3d`  [Crossing]
- Planned Crosses → `/plannedcrosses`  [Crossing]
- Progeny → `/progeny`  [Crossing]
- Locations → `/locations`  [Breeding]
- Pipeline → `/pipeline`  [Breeding]
- Programs → `/programs`  [Breeding]
- Seasons → `/seasons`  [Breeding]
- Studies → `/studies`  [Breeding]
- Trials → `/trials`  [Breeding]

### Knowledge (6 pages)

- Federated Assets → `/data/federated-assets`  [Federated Assets]
- Glossary → `/glossary`  [Glossary]
- Help Center → `/help`  [Help Center]
- Knowledge Graph → `/knowledge-graph`  [Knowledge Graph]
- Research Assets → `/knowledge/research-assets`  [Research Assets]
- Training Hub → `/knowledge/training`  [Training Hub]

### Trials (6 pages)

- Experiment Designer → `/experiment-designer`
- Stability Analysis → `/stability-analysis`
- Trial Network → `/trial-network`
- Trial Summary → `/trial-summary`
- Trial Design → `/trialdesign`
- Trial Planning → `/trialplanning`

### Field (10 pages)

- Field Map → `/field-map`
- Field Planning → `/field-planning`
- Field Scanner → `/field-scanner`
- Field Book → `/fieldbook`
- Field Layout → `/fieldlayout`
- Harvest Log → `/harvest-log`
- Labels → `/labels`
- Nursery → `/nursery`
- Plot History → `/plot-history`
- Yield Map → `/yieldmap`

### Germplasm (6 pages)

- Germplasm → `/germplasm`
- Collection → `/germplasm-collection`
- Compare → `/germplasm-comparison`
- Passport → `/germplasm-passport`
- Search → `/germplasm-search`
- New Accession → `/germplasm/new`

### Seed Bank (12 pages)

- Dashboard → `/seed-bank`  [Overview]
- Vault Monitoring → `/seed-bank/monitoring`  [Overview]
- Offline Data Entry → `/seed-bank/offline`  [Overview]
- Vault Management → `/seed-bank/vault`  [Overview]
- Accession Search → `/seed-bank/accessions`  [Accession Search]
- Register New → `/seed-bank/accessions/new`  [Accession Search]
- Conservation Status → `/seed-bank/conservation`  [Conservation]
- Regeneration Planning → `/seed-bank/regeneration`  [Conservation]
- Viability Testing → `/seed-bank/viability`  [Conservation]
- Germplasm Exchange → `/seed-bank/exchange`  [Exchange]
- MCPD Exchange → `/seed-bank/mcpd`  [Exchange]
- MTA Management → `/seed-bank/mta`  [Exchange]

### Seed Operations (9 pages)

- Alerts → `/seed-operations/alerts`  [Inventory]
- Seed Lots → `/seed-operations/lots`  [Inventory]
- Warehouse → `/seed-operations/warehouse`  [Inventory]
- Certificates → `/seed-operations/certificates`  [Lab Testing]
- Samples → `/seed-operations/samples`  [Lab Testing]
- Tests → `/seed-operations/testing`  [Lab Testing]
- Create Dispatch → `/seed-operations/dispatch`  [Dispatch]
- History → `/seed-operations/dispatch-history`  [Dispatch]
- Firms → `/seed-operations/firms`  [Dispatch]

### Sensor Networks (5 pages)

- Dashboard → `/sensor-networks`
- Aggregates → `/sensor-networks/aggregates`
- Alerts → `/sensor-networks/alerts`
- Devices → `/sensor-networks/devices`
- Live Data → `/sensor-networks/live`

### Soil (6 pages)

- Soil Analysis → `/soil-analysis`
- Nutrient Dashboard → `/soil-nutrients`
- Carbon Tracker → `/soil-nutrients/carbon`
- Prescriptions → `/soil-nutrients/prescriptions`
- Soil Health → `/soil-nutrients/soil-health`
- Soil Tests → `/soil-nutrients/soil-tests`

### Sustainability (1 pages)

- Sustainability → `/sustainability`

### Water & Irrigation (8 pages)

- Dashboard → `/water-irrigation`  [Overview]
- Aquifer Monitor → `/water-irrigation/aquifer`  [Monitoring]
- Water Footprint → `/water-irrigation/footprint`  [Monitoring]
- Soil Moisture → `/water-irrigation/moisture`  [Monitoring]
- Water Balance → `/water-irrigation/balance`  [Irrigation]
- Deficit Irrigation → `/water-irrigation/deficit`  [Irrigation]
- ET Calculator → `/water-irrigation/et`  [Irrigation]
- Irrigation Schedules → `/water-irrigation/schedules`  [Irrigation]

---

## 3. Alternative: keep 3 levels but auto-expand

Instead of flattening, keep Division → Section → Page but:
- Auto-expand the first section of each division on hover.
- Add a "recent/favorites" shortcut bar at depth 1.
- This preserves grouping while reducing clicks for frequent pages.

## 4. Recommendation

**Option A (flatten):** Simpler, fewer clicks, but loses section grouping. Good if divisions have ≤8 pages.

**Option B (auto-expand):** Preserves grouping, slightly more complex. Good if divisions have >8 pages.

**Suggested:** Option B for divisions with >8 pages (Breeding 22, Genomics 14, Phenotyping 13, Seed Bank 12, Seed Operations 9, Field 10, Earth Systems 8), Option A for the rest.

## 5. Implementation steps (if approved)

1. Update `src/platform/workspace/divisions.ts` — remove `sections` nesting, flatten `items` to division level.
2. Update `ShellSidebar.tsx` — render flat list with section tag as a subtle label.
3. Update `Breadcrumbs.tsx` — drop section from breadcrumb path.
4. Update `Mahasarthi*.tsx` — flatten navigation.
5. Update `ContextualTabs.tsx` — adapt to flat structure.
6. Update `navigation-derived.ts` — flatten derived routes.
7. Update tests (`shellNavigationResolver.test.ts`, `BijMantraDesktop.test.tsx`, etc.).
8. Regenerate `route-manifest.json`.

## 6. Decision

| Option | Pros | Cons |
|---|---|---|
| A: Flatten to depth 2 | Fewer clicks, simpler | Loses section grouping for large divisions |
| B: Auto-expand sections | Preserves grouping | More complex UI |
| C: Hybrid (A for small, B for large) | Best of both | Two code paths |

> Pick A, B, or C and I'll implement.
