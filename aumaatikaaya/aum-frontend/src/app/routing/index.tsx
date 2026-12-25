/**
 * App routing composition — composes capability-owned routes.
 *
 * Ownership: app/routing
 * Global router aggregates capability contributions but does not own
 * domain route internals (§21). Each capability owns its routes.
 */

import { lazy } from 'react';
import { readinessPath } from '@/app/assurance/paths';
import type { RouteObject } from 'react-router-dom';
import { getEnabledCapabilityRoutes } from '@/app/composition/capabilities';

// Legacy route imports — will be progressively replaced by capability
// contributions. Kept for incremental migration (§25).
import { agronomyRoutes } from '@/capabilities/field-research/field/routes/agronomyRoutes';

const ReadinessDashboard = typeof __AUM_ASSURANCE__ !== 'undefined' && __AUM_ASSURANCE__
  ? lazy(() => import('@/app/assurance/ReadinessDashboard'))
  : null;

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
    ...agronomyRoutes,
  ];
  const legacyRoutes = legacyCandidates.filter((route) => {
    if (typeof route.path !== 'string' || route.path.length === 0) return true;
    if (registeredPaths.has(route.path)) return false;
    registeredPaths.add(route.path);
    return true;
  });

  const routes = [...capabilityRoutes, ...legacyRoutes];
  if (ReadinessDashboard) routes.unshift({ path: readinessPath, element: <ReadinessDashboard /> });
  return routes;
}
