# Vegas Principle — Proposed Frontend Folder Structure

> **Philosophy:** "What happens in Vegas, stays in Vegas." Each capability module owns its routes, pages, components, data, domain, state, and tests. Nothing leaks into global `src/routes/`, `src/pages/`, or `src/components/`. Mirrors the backend's capability-first layout (`aum-backend/capabilities/aum-<name>/`).

---

## 1. Target tree (proposed)

```
src/
├── app/                          # App shell only (no domain logic)
│   ├── bootstrap/                # App entry, providers, init
│   ├── routing/                  # Aggregates capability routes (thin)
│   │   └── index.tsx             # composes getEnabledCapabilityRoutes()
│   ├── shell/                    # Layout, navigation chrome
│   └── composition/              # Capability registry, feature flags
│
├── capabilities/                 # ONE folder per capability (Vegas boundary)
│   └── <capability>/
│       ├── index.ts              # public barrel (only export what others may use)
│       ├── manifest.ts           # metadata, routes, permissions, lifecycle
│       ├── routes/
│       │   └── index.tsx         # ALL routes owned by this capability
│       ├── ui/
│       │   ├── pages/            # page components
│       │   └── components/       # capability-local components
│       ├── data/                 # API services, queries
│       ├── domain/               # types, models, pure logic
│       ├── state/                # zustand stores (if any)
│       ├── hooks/                # capability-local hooks
│       └── tests/                # unit/integration tests
│
├── platform/                     # Cross-cutting infra (auth, sync, workspace, ai-runtime)
│   ├── auth/
│   ├── sync/
│   ├── workspace/
│   ├── ai-runtime/
│   └── ... (each is its own module with index.ts barrel)
│
├── shared/                       # Truly generic, capability-agnostic UI primitives
│   ├── ui/                       # shadcn primitives (Button, Card, Table...)
│   ├── lib/                      # generic utils (cn, date, etc.)
│   └── hooks/                    # generic hooks
│
├── config/                       # App-level config (env, flags)
└── types/                        # ONLY global primitive types; capability types live in capabilities/<cap>/domain
```

---

## 2. What moves where (migration map)

### Legacy `src/routes/*.tsx` → capabilities

| Legacy file | Target capability | Status |
|---|---|---|
| `routes/admin.tsx` | `capabilities/administration/routes/` | done (empty, removed) |
| `routes/ai.tsx` | `capabilities/ai/routes/` | done (empty, removed) |
| `routes/breeding.tsx` | `capabilities/plant-breeding/breeding-workflows/routes/` | done (re-export, removed) |
| `routes/commercial.tsx` | `capabilities/commercial/routes/` | done (removed) |
| `routes/genomics.tsx` | `capabilities/plant-breeding/genomic-analysis/routes/` | done (empty, removed) |
| `routes/weather.tsx` | `capabilities/field-research/.../weather` | done (empty, removed) |
| `routes/core.tsx` | administration / ai / core (mixed) | pending (39 unmigrated paths) |
| `routes/crop_systems.tsx` | field-research/crop-protection + crop-intelligence | pending (6 paths) |
| `routes/field.tsx` | field-research/field | pending (3 paths) |
| `routes/future.tsx` | (roadmap/preview — review) | pending (13 paths) |
| `routes/seed_ops.tsx` | seed-operations (alias) | keep alias or migrate `/traceability` |

### Legacy `src/pages/` → capabilities (if any remain)
- All page components should live under `capabilities/<cap>/ui/pages/`. No top-level `src/pages/`.

### Legacy `src/components/` → capabilities or shared
- `src/components/charts/*`, `src/components/maps/*`, etc. → move into owning capability's `ui/components/` or `shared/ui/` if truly generic.
- `src/components/devguru` → `capabilities/ai/ui/components/devguru` (or `platform/ai-runtime`).

### `src/shared/` → keep only truly generic
- `shared/ui/` (shadcn primitives) stays.
- `shared/lib/`, `shared/hooks/` stay if generic; capability-specific ones move.

### `src/platform/` → keep (cross-cutting infra)
- Already well-organized. Keep as-is, but ensure each has a barrel `index.ts`.

---

## 3. Vegas rules (enforcement)

1. **No cross-capability imports of internals.** Capability A may only import from Capability B's `index.ts` barrel (public API). Never `capabilities/B/ui/pages/X`.
2. **Routes live in `capabilities/<cap>/routes/`.** No new routes in `src/routes/`. The legacy `src/routes/` folder is being emptied.
3. **Types live in `capabilities/<cap>/domain/`.** Global `src/types/` only for primitives (WorkspaceId, etc.) — and even those should eventually move.
4. **Tests live next to code:** `capabilities/<cap>/tests/` or `*.test.tsx` beside the file.
5. **No capability reads another capability's data layer directly.** Use contracts (aum-contracts / generated TS types).
6. **Each capability has a `manifest.ts`** declaring routes, permissions, lifecycle — single source of truth for the router.
7. **`app/routing/index.tsx` only aggregates** — it calls `getEnabledCapabilityRoutes()` and adds nothing domain-specific.

---

## 4. What stays global (exceptions)

- `app/` (shell, routing, bootstrap)
- `platform/` (auth, sync, workspace, ai-runtime) — cross-cutting infra
- `shared/ui/` (shadcn primitives only)
- `shared/lib/` (generic utils: cn, date formatting)
- `config/` (env, flags)
- `types/` (minimal global primitives)

---

## 5. Migration order (suggested)

1. ✅ Remove empty/re-export legacy route files (done).
2. Migrate `core.tsx` (39 paths) → split into administration + ai capabilities.
3. Migrate `crop_systems.tsx` (6 paths) → field-research.
4. Migrate `field.tsx` (3 paths) → field-research/field.
5. Migrate `seed_ops.tsx` (1 missing `/traceability`) → seed-operations (add route).
6. Review `future.tsx` (13 paths) → promote or drop.
7. Move `src/components/*` into owning capabilities or `shared/`.
8. Move `src/pages/*` (if any) into capabilities.
9. Delete `src/routes/` folder entirely once empty.
10. Enforce via `check-boundaries` tool (extend to frontend).

---

## 6. Decision column (for your review)

| Item | Decision needed | My recommendation |
|---|---|---|
| `/traceability` route | migrate to seed-operations or drop? | migrate |
| `future.tsx` 13 preview routes | promote to real capabilities or drop? | drop (roadmap) |
| `/vision/*` vs `/ai-vision/*` vs `/plant-vision/*` | consolidate into one namespace? | consolidate to `/ai/vision/*` |
| `reeva/` redirect | keep for compat or remove? | remove (typo) |
| `seed-ops/` alias tree | keep for compat or remove? | remove (app not in prod) |
| Aggregate divisions (`plant-breeding` etc.) | remove route copies? | remove |
| `Mahasarthi` / `outer-rims` routes | keep or remove? | remove (legacy experiment) |
| `help/docs` | move to top-level `/docs`? | move |

> Fill in the "Decision" column and I'll execute the remaining migrations autonomously.
