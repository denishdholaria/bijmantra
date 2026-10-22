/**
 * App routing composition — composes capability-owned routes.
 *
 * Ownership: app/routing
 * Global router aggregates capability contributions but does not own
 * domain route internals (§21). Each capability owns its routes.
 */

import type { RouteObject } from 'react-router-dom';
import { getEnabledCapabilityRoutes } from '@/app/composition/capabilities';

// Legacy route imports — will be progressively replaced by capability
// contributions. Kept for incremental migration (§25).
import { coreRoutes } from '@/routes/core';
import { breedingRoutes } from '@/routes/breeding';
import { seedOpsRoutes } from '@/routes/seed_ops';
import { genomicsRoutes } from '@/routes/genomics';
import { commercialRoutes } from '@/routes/commercial';
import { cropSystemsRoutes } from '@/routes/crop_systems';
import { futureRoutes } from '@/routes/future';
import { adminRoutes } from '@/routes/admin';
import { aiRoutes } from '@/routes/ai';
import { fieldRoutes } from '@/routes/field';
import { weatherRoutes } from '@/routes/weather';
import { agronomyRoutes } from '@/capabilities/field-research/field/routes/agronomyRoutes';

export const PLANT_SCIENCES_RELEASE_0_1_PATHS = [
  '/germplasm',
  '/germplasm/new',
  '/germplasm/:germplasmDbId',
  '/germplasm-passport',
  '/germplasm-search',
  '/crossingprojects',
  '/crosses',
  '/crosses/new',
  '/crosses/:id',
  '/trial-setup',
  '/trial-studies',
  '/variables/setup',
  '/variables',
  '/variables/:id',
  '/observationunits',
  '/observationunits/new',
  '/observations',
  '/observations/collect',
  '/selections',
  '/selections/new',
  '/selections/:id',
  '/reevu/selection-evidence',
] as const;

export function getPlantSciencesRelease01Routes(): RouteObject[] {
  const routes = createAppRoutes();
  return PLANT_SCIENCES_RELEASE_0_1_PATHS.flatMap((path) => {
    const route = routes.find((candidate) => candidate.path === path);
    return route ? [route] : [];
  });
}

export function createAppRoutes(): RouteObject[] {
  // Capability routes take precedence; they are the new ownership model.
  const capabilityRoutes = getEnabledCapabilityRoutes();

  // Capability routes win; the first legacy owner wins collisions among old routes.
  const registeredPaths = new Set(capabilityRoutes.flatMap((route) =>
    typeof route.path === 'string' && route.path.length > 0 ? [route.path] : [],
  ));
  const legacyCandidates: RouteObject[] = [
    ...coreRoutes,
    ...breedingRoutes,
    ...seedOpsRoutes,
    ...genomicsRoutes,
    ...commercialRoutes,
    ...cropSystemsRoutes,
    ...futureRoutes,
    ...adminRoutes,
    ...aiRoutes,
    ...fieldRoutes,
    ...agronomyRoutes,
    ...weatherRoutes,
  ];
  const legacyRoutes = legacyCandidates.filter((route) => {
    if (typeof route.path !== 'string' || route.path.length === 0) return true;
    if (registeredPaths.has(route.path)) return false;
    registeredPaths.add(route.path);
    return true;
  });

  return [...capabilityRoutes, ...legacyRoutes];
}
