/**
 * Breeding routes — legacy barrel (now delegates to capability packs).
 *
 * Ownership: capabilities/breeding/routes (canonical) + capabilities/germplasm/routes
 * This file remains for incremental migration (§12). New code should import
 * from the capability public boundary `@/capabilities/breeding` or via
 * `app/routing` composition.
 *
 * Dependency direction: routes/breeding -> capabilities (public API only)
 * The app/routing layer will compose capability routes directly, avoiding
 * this barrel in the final state (§9 no god registry).
 */

import { lazy, Suspense } from 'react';
import type { RouteObject } from 'react-router-dom';
import { ProtectedRoute } from '@/components/ProtectedRoute';
import { breedingRoutes as capabilityBreedingRoutes } from '@/capabilities/plant-breeding/breeding-workflows/routes';
import { germplasmRoutes } from '@/capabilities/plant-breeding/germplasm/routes';

const Layout = lazy(() => import('@/components/Layout').then((m) => ({ default: m.Layout })));

const wrap = (Component: React.LazyExoticComponent<any> | React.ComponentType) => (
  <ProtectedRoute>
    <Suspense fallback={<div className="h-screen w-screen flex items-center justify-center">Loading Layout...</div>}>
      <Layout>
        <Suspense fallback={<div className="p-8 text-center">Loading Content...</div>}>
          <Component />
        </Suspense>
      </Layout>
    </Suspense>
  </ProtectedRoute>
);

// Phenotyping routes have moved to capabilities/phenotyping (_traits, scales, observations) — removed from breeding legacy.
// PerformanceRanking/SpatialAnalysis moved to breeding-workflows/field-research canonical routes (D4b).

export const breedingRoutes: RouteObject[] = [
  ...capabilityBreedingRoutes,
  ...germplasmRoutes,
];
