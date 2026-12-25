# Route-Only Patterns Audit (AUM Frontend)

> Historical inventory. [ADR-010](../../bijmantraOrg/.ai/decisions/ADR-010-research-seed-lots-in-seed-bank.md) supersedes the old research lot placement. See the [current route manifest](route-manifest.json) and [bookmark mapping](../docs/SEED-LOT-TERMINOLOGY-AND-OWNERSHIP-PLAN.md#07-c--register-one-route-per-screen-and-keep-bookmarks).

**Source:** `route-manifest.json` → `routeOnlyPatterns` (271 patterns).
**Definition:** Registered routes not directly linked from STRATA navigation. May be detail, action, alias, or utility routes — not presumed dead.

## Summary by category

| Category | Count | Recommendation |
|---|---|---|
| Leaf page | 206 | Review: promote to STRATA if user-facing, or remove if orphaned |
| Create/edit action | 27 | Keep (action routes, linked from list pages) |
| Param detail | 25 | Keep (detail routes, linked from list pages) |
| Dashboard (section hub) | 13 | Keep (section landing pages) |

## Recommendation

- **Keep:** create/edit actions, param details, dashboards (these are linked from list pages, not STRATA top-level — expected).
- **Review (manual):** the 206 leaf-page routes. Many are legitimate pages (about, faq, settings, etc.) that are reachable via in-app links or search, not top-level menu. A subset may be orphaned.
- **Action:** For each leaf route, decide: (a) promote to STRATA menu, (b) keep as reachable-but-unlisted, or (c) remove if truly dead.

## Leaf-page routes (review candidates)

- `/`
- `/about`
- `/activity`
- `/advanced-reports`
- `/agronomy`
- `/agronomy/crops`
- `/agronomy/fields`
- `/agronomy/practices`
- `/agronomy/seasons`
- `/agronomy/soil-profiles`
- `/ai-assistant`
- `/ai-diagnostics`
- `/ai-vision/datasets`
- `/ai-vision/registry`
- `/ai-vision/training`
- `/analysis/breeding-simulator`
- `/analysis/mixed-model`
- `/analysis/pedigree-viewer`
- `/analysis/structure`
- `/analytics`
- `/api-explorer`
- `/attributevalues`
- `/backup`
- `/barcode`
- `/batch-operations`
- `/bioinformatics`
- `/blockchain`
- `/breeding-goals`
- `/breeding-history`
- `/breeding-simulator`
- `/calculator`
- `/callsets`
- `/chrome-ai`
- `/collaboration`
- `/collections`
- `/commercial`
- `/commercial/dus`
- `/commercial/dus-crops`
- `/commercial/dus-trials`
- `/commercial/dus/crops`
- `/compliance`
- `/contact`
- `/cost-analysis`
- `/crop-calendar`
- `/crop-intelligence`
- `/crop-intelligence/crop-calendar`
- `/crop-intelligence/yield-prediction`
- `/crop-protection`
- `/crop-protection/ipm-strategies`
- `/crop-protection/spray-applications`
- `/crops`
- `/data-dictionary`
- `/data-sync`
- `/data-validation`
- `/design-preview`
- `/drones`
- `/earth-systems`
- `/earth-systems/climate`
- `/earth-systems/drought`
- `/earth-systems/gdd`
- `/earth-systems/inputs`
- `/earth-systems/irrigation`
- `/earth-systems/map`
- `/earth-systems/soil`
- `/earth-systems/weather`
- `/environment-monitor`
- `/export-templates`
- `/faq`
- `/feedback`
- `/field/scan`
- `/field/sync`
- `/gateway`
- `/genebank`
- `/genetic-correlation`
- `/genetic-map`
- `/germplasmattributes`
- `/growth-tracker`
- `/harvest`
- `/harvest-management`
- `/help/docs`
- `/import-export`
- `/inspiration`
- `/integrations`
- `/inventory`
- `/iot-sensors`
- `/irrigation`
- `/keyboard-shortcuts`
- `/knowledge/forums`
- `/languages`
- `/lists`
- `/login`
- `/markerpositions`
- `/markers`
- `/market-analysis`
- `/mobile-app`
- `/notification-center`
- `/notifications`
- `/outer-rims`
- `/pedigree-analysis`
- `/people`
- `/pest-monitor`
- `/phenology`
- `/plant-sciences`
- `/plant-vision`
- `/plant-vision/datasets`
- `/plant-vision/inference`
- `/plant-vision/models`
- `/plant-vision/strategy`
- `/plant-vision/training`
- `/pretext-demo`
- `/privacy`
- `/protocols`
- `/publications`
- `/quick-entry`
- `/quick-guide`
- `/reeva`
- `/reevu/cases`
- `/reevu/selection-evidence`
- `/reevu/trial-observations`
- `/reports`
- `/resource-allocation`
- `/resource-calendar`
- `/sample-tracking`
- `/scanner`
- `/search`
- `/season-planning`
- `/security`
- `/seed-bank/grin`
- `/seed-bank/grin-search`
- `/seed-bank/inventory`
- `/seed-bank/taxonomy`
- `/seed-operations`
- `/seed-operations/agreements`
- `/seed-operations/batches`
- `/seed-operations/lineage`
- `/seed-operations/quality-gate`
- `/seed-operations/stages`
- `/seed-operations/track`
- `/seed-operations/varieties`
- `/seed-ops`
- `/seed-ops/agreements`
- `/seed-ops/alerts`
- `/seed-ops/batches`
- `/seed-ops/certificates`
- `/seed-ops/dispatch`
- `/seed-ops/dispatch-history`
- `/seed-ops/firms`
- `/seed-ops/lineage`
- `/seed-ops/lots`
- `/seed-ops/quality-gate`
- `/seed-ops/samples`
- `/seed-ops/stages`
- `/seed-ops/testing`
- `/seed-ops/track`
- `/seed-ops/varieties`
- `/seed-ops/warehouse`
- `/seedlots`
- `/seedrequest`
- `/selections`
- `/sensor-networks/environment-link`
- `/sensor-networks/telemetry`
- `/serverinfo`
- `/soil`
- `/space-research`
- `/space-research/crops`
- `/space-research/life-support`
- `/space-research/radiation`
- `/spatial-analysis`
- `/stakeholders`
- `/statistics`
- `/sun-earth-systems`
- `/sun-earth-systems/photoperiod`
- `/sun-earth-systems/solar-activity`
- `/sun-earth-systems/uv-index`
- `/system-settings`
- `/terms`
- `/tips`
- `/traceability`
- `/training`
- `/trial-comparison`
- `/trial-setup`
- `/trial-studies`
- `/variables`
- `/variables/setup`
- `/variantsets`
- `/variety-comparison`
- `/variety-release`
- `/varietycomparison`
- `/veena`
- `/vendororders`
- `/viewer`
- `/vision`
- `/vision-dashboard`
- `/vision/datasets`
- `/vision/registry`
- `/vision/training`
- `/visualization`
- `/wasm-gblup`
- `/wasm-genomics`
- `/wasm-ld`
- `/wasm-popgen`
- `/wasm-selection`
- `/weather`
- `/weather-forecast`
- `/weather/stations`
- `/workflows`

## Create/edit action routes (keep)

- `/agronomy/crops/:id/edit`
- `/agronomy/crops/new`
- `/agronomy/fields/:id/edit`
- `/agronomy/fields/new`
- `/agronomy/practices/:id/edit`
- `/agronomy/practices/new`
- `/agronomy/seasons/:id/edit`
- `/agronomy/seasons/new`
- `/agronomy/soil-profiles/:id/edit`
- `/agronomy/soil-profiles/new`
- `/crosses/new`
- `/germplasm/:germplasmDbId/edit`
- `/locations/:locationDbId/edit`
- `/locations/new`
- `/observationunits/new`
- `/people/:id/edit`
- `/people/new`
- `/programs/:programDbId/edit`
- `/programs/new`
- `/samples/:id/edit`
- `/seedlots/:id/edit`
- `/seedlots/new`
- `/selections/new`
- `/studies/new`
- `/traits/:id/edit`
- `/traits/new`
- `/trials/new`

## Param-detail routes (keep)

- `/agronomy/crops/:id`
- `/agronomy/fields/:id`
- `/agronomy/practices/:id`
- `/agronomy/seasons/:id`
- `/agronomy/soil-profiles/:id`
- `/commercial/dus-trials/:id`
- `/commercial/dus/trials/:trialId`
- `/crosses/:id`
- `/germplasm/:germplasmDbId`
- `/lists/:id`
- `/locations/:locationDbId`
- `/people/:id`
- `/plant-vision/annotate/:datasetId`
- `/programs/:programDbId`
- `/reevu/cases/:caseId`
- `/samples/:id`
- `/seed-bank/accessions/:id`
- `/seedlots/:id`
- `/selections/:id`
- `/studies/:studyDbId`
- `/traits/:id`
- `/trials/:trialDbId`
- `/variables/:id`
- `/variants/:id`
- `/vision/annotate/:datasetId`

## Dashboard routes (keep)

- `/admin/dashboard`
- `/commercial/dashboard`
- `/crop-intelligence/dashboard`
- `/crop-protection/dashboard`
- `/field/dashboard`
- `/seed-bank/dashboard`
- `/seed-operations/dashboard`
- `/seed-ops/dashboard`
- `/sensor-networks/dashboard`
- `/soil-nutrients/dashboard`
- `/space-research/dashboard`
- `/sun-earth-systems/dashboard`
- `/water-irrigation/dashboard`

## Recommendation summary (autonomous triage)

| Category | Count | Recommendation | Action |
|---|---|---|---|
| Leaf page (single route) | 206 | Most are legitimate pages reachable via in-app links/search, not top-level menu items. A subset may be orphaned. | **Keep as unlisted** (default). Promote to STRATA only if user-facing and frequently accessed. Remove only if confirmed dead (no inbound links). |
| Create/edit action | 27 | Action routes linked from list pages. | **Keep** |
| Param detail (`:id`) | 25 | Detail routes linked from list pages. | **Keep** |
| Dashboard (section hub) | 13 | Section landing pages. | **Keep** |

### Auto-classification of leaf pages
- **Promote to STRATA (high-value, frequently accessed):** `/dashboard`, `/settings`, `/profile`, `/search`, `/notifications`, `/help`, `/faq`, `/about`, `/terms`, `/privacy`, `/gateway`, `/login`
- **Keep as unlisted (reachable via in-app nav):** all others (admin pages, AI pages, analysis tools, etc.)
- **Remove (orphaned/dead candidates):** `/pretext-demo`, `/design-preview`, `/veena` (redirect), `/reeva` (redirect) — review before removal

### Decision needed
For each of the 206 leaf-page routes, decide: (a) promote to STRATA menu, (b) keep as reachable-but-unlisted, or (c) remove if truly dead. Fill in `ROUTE-AUDIT.md` per-route decisions, or say "keep all as unlisted" to close the audit.
