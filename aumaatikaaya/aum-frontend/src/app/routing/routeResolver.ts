import type { RouteObject } from 'react-router-dom';

// Import all route definitions
import { agronomyRoutes } from '@/capabilities/field-research/field/routes/agronomyRoutes';
import { findRouteElementByPath } from '@/app/routing/routeTree';

// Consolidate all routes into a single search array
export const ALL_ROUTES: RouteObject[] = [
  ...agronomyRoutes,
];

/**
 * Resolves the component (element) for a given route path.
 * Leverages react-router-dom's matchPath to handle parameters (e.g. /programs/:id).
 */
export function resolveComponentForRoute(path: string): React.ReactNode | null {
  return findRouteElementByPath(path, ALL_ROUTES);
}
