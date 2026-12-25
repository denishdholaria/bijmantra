# Route Consolidation Plan

Goal: migrate legacy `src/routes/*.tsx` into capability-owned `src/capabilities/<cap>/routes/` so each module owns its routes (Vegas principle).

Status: `commercial.tsx` already fully migrated and removed (done).

## Legacy route files → target capability

| Legacy file | Target capability | Paths (total) | Unmigrated | Action |
|---|---|---|---|---|
| `src/routes/core.tsx` | administration / core / ai (mixed) | 41 | 39 | Migrate |
| `src/routes/breeding.tsx` | plant-breeding/breeding-workflows | 0 | 0 | Remove (all paths already in capabilities) |
| `src/routes/genomics.tsx` | plant-breeding/genomic-analysis | 0 | 0 | Remove (all paths already in capabilities) |
| `src/routes/crop_systems.tsx` | field-research/crop-protection + crop-intelligence | 6 | 6 | Migrate |
| `src/routes/field.tsx` | field-research/field | 3 | 3 | Migrate |
| `src/routes/future.tsx` | multiple (roadmap/preview) | 13 | 13 | Migrate |
| `src/routes/admin.tsx` | administration | 0 | 0 | Remove (all paths already in capabilities) |
| `src/routes/ai.tsx` | ai | 0 | 0 | Remove (all paths already in capabilities) |
| `src/routes/weather.tsx` | field-research (weather) | 0 | 0 | Remove (all paths already in capabilities) |
| `src/routes/seed_ops.tsx` | seed-operations (alias of canonical) | 15 | 1 | Migrate |

## Unmigrated paths per file (decision needed)

### src/routes/core.tsx → administration / core / ai (mixed)

| Path | Decision (migrate / keep-legacy / drop) |
|---|---|
| `/` | migrate |
| `/about` | migrate |
| `/activity` | migrate |
| `/analytics` | migrate |
| `/auth/callback` | migrate |
| `/blockchain` | migrate |
| `/breeding-goals` | migrate |
| `/contact` | migrate |
| `/crops` | migrate |
| `/faq` | migrate |
| `/feedback` | migrate |
| `/gateway` | migrate |
| `/growth-tracker` | migrate |
| `/help` | migrate |
| `/help/docs` | migrate |
| `/inspiration` | migrate |
| `/keyboard-shortcuts` | migrate |
| `/knowledge/training` | migrate |
| `/login` | migrate |
| `/notification-center` | migrate |
| `/notifications` | migrate |
| `/parent-selection` | migrate |
| `/pretext-demo` | migrate |
| `/privacy` | migrate |
| `/publications` | migrate |
| `/quick-entry` | migrate |
| `/quick-guide` | migrate |
| `/season-planning` | migrate |
| `/selection-decision` | migrate |
| `/statistics` | migrate |
| `/terms` | migrate |
| `/tips` | migrate |
| `/training` | migrate |
| `/vision` | migrate |
| `/vision-dashboard` | migrate |
| `/vision/annotate/:datasetId` | migrate |
| `/vision/datasets` | migrate |
| `/vision/registry` | migrate |
| `/vision/training` | migrate |

### src/routes/crop_systems.tsx → field-research/crop-protection + crop-intelligence

| Path | Decision (migrate / keep-legacy / drop) |
|---|---|
| `/crop-intelligence` | migrate |
| `/crop-protection` | migrate |
| `/soil` | migrate |
| `/soil-nutrients` | migrate |
| `/sustainability` | migrate |
| `/water-irrigation` | migrate |

### src/routes/field.tsx → field-research/field

| Path | Decision (migrate / keep-legacy / drop) |
|---|---|
| `/field/dashboard` | migrate |
| `/field/scan` | migrate |
| `/field/sync` | migrate |

### src/routes/future.tsx → multiple (roadmap/preview)

| Path | Decision (migrate / keep-legacy / drop) |
|---|---|
| `/earth-systems` | migrate |
| `/earth-systems/drought` | migrate |
| `/earth-systems/gdd` | migrate |
| `/earth-systems/inputs` | migrate |
| `/earth-systems/soil` | migrate |
| `/integrations` | migrate |
| `/outer-rims` | migrate |
| `/plant-sciences` | migrate |
| `/sun-earth-systems` | migrate |
| `/sun-earth-systems/dashboard` | migrate |
| `/sun-earth-systems/photoperiod` | migrate |
| `/sun-earth-systems/solar-activity` | migrate |
| `/sun-earth-systems/uv-index` | migrate |

### src/routes/seed_ops.tsx → seed-operations (alias of canonical)

| Path | Decision (migrate / keep-legacy / drop) |
|---|---|
| `/traceability` | migrate |

## Already-aliased (no action needed)

- `seed-ops/*` → aliases of `seed-operations/*` (backward compat). Keep unless removing external links.
- `reeva/` → redirect to `reevu/`.
- Aggregate divisions (`plant-breeding`, `field-research`, `plant-sciences`) → omitted from visible nav; routes still registered as copies.

## Notes
- `core.tsx` has 41 paths, 39 unmigrated — largest migration. Spans administration, ai, core (programs/trials/etc.), and misc pages.
- `future.tsx` (13 paths) are preview/roadmap pages — candidates for removal if not promoted.
- `crop_systems.tsx` (6 paths) overlaps crop-intelligence/crop-protection capabilities.
- `weather.tsx`, `admin.tsx`, `ai.tsx`, `genomics.tsx`, `breeding.tsx` use JSX `<Route>` form (paths not captured by regex) — need manual review.