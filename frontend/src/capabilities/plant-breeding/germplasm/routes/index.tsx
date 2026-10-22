/**
 * Germplasm routes — capability-owned route contributions.
 *
 * Ownership: capabilities/germplasm/routes
 * The global router composes these contributions (§21). No giant global
 * routes file owns germplasm internals.
 */

import { lazy, Suspense } from 'react';
import type { RouteObject } from 'react-router-dom';
import { ProtectedRoute } from '@/platform/auth';
import { CapabilityProtectedRoute } from '@/components/CapabilityProtectedRoute';
import { germplasmCapabilityId } from '../manifest';

const Layout = lazy(() => import('@/components/Layout').then((m) => ({ default: m.Layout })));

// Lazy imports via capability's own ui/pages. During migration these
// re-export from src/pages; after file moves they will resolve locally.
const Germplasm = lazy(() => import('../ui/pages').then((m) => ({ default: m.Germplasm })));
const GermplasmForm = lazy(() => import('../ui/pages').then((m) => ({ default: m.GermplasmForm })));
const GermplasmDetail = lazy(() => import('../ui/pages').then((m) => ({ default: m.GermplasmDetail })));
const GermplasmEdit = lazy(() => import('../ui/pages').then((m) => ({ default: m.GermplasmEdit })));
const GermplasmPassport = lazy(() => import('../ui/pages').then((m) => ({ default: m.GermplasmPassport })));
const GermplasmSearch = lazy(() => import('../ui/pages').then((m) => ({ default: m.GermplasmSearch })));
const GermplasmComparison = lazy(() =>
  import('../ui/pages').then((m) => ({ default: m.GermplasmComparison })),
);
const GermplasmAttributes = lazy(() =>
  import('../ui/pages').then((m) => ({ default: m.GermplasmAttributes })),
);
const GermplasmAttributeValues = lazy(() =>
  import('../ui/pages').then((m) => ({ default: m.GermplasmAttributeValues })),
);
const GermplasmCollection = lazy(() =>
  import('../ui/pages').then((m) => ({ default: m.GermplasmCollection })),
);

function wrap(p: React.LazyExoticComponent<React.ComponentType> | React.ComponentType) {
  const C = p as React.ComponentType;
  return (
    <ProtectedRoute>
      <Suspense fallback={<div className="h-screen w-screen flex items-center justify-center">Loading Layout...</div>}>
        <Layout>
          <Suspense fallback={<div className="p-8 text-center">Loading Content...</div>}>
            <C />
          </Suspense>
        </Layout>
      </Suspense>
    </ProtectedRoute>
  );
}

function wrapCapability(p: React.LazyExoticComponent<React.ComponentType> | React.ComponentType) {
  const C = p as React.ComponentType;
  return (
    <ProtectedRoute>
      <CapabilityProtectedRoute
        capabilityId={germplasmCapabilityId}
        requiredPermission="germplasm.read"
        requiredDataScopes={['organization', 'accession']}
      >
        <Suspense fallback={<div className="h-screen w-screen flex items-center justify-center">Loading Layout...</div>}>
          <Layout>
            <Suspense fallback={<div className="p-8 text-center">Loading Content...</div>}>
              <C />
            </Suspense>
          </Layout>
        </Suspense>
      </CapabilityProtectedRoute>
    </ProtectedRoute>
  );
}

export const germplasmRoutes: RouteObject[] = [
  { path: '/germplasm', element: wrapCapability(Germplasm) },
  { path: '/germplasm/new', element: wrapCapability(GermplasmForm) },
  { path: '/germplasm/:germplasmDbId', element: wrapCapability(GermplasmDetail) },
  { path: '/germplasm/:germplasmDbId/edit', element: wrapCapability(GermplasmEdit) },
  { path: '/germplasm-passport', element: wrapCapability(GermplasmPassport) },
  { path: '/germplasm-search', element: wrapCapability(GermplasmSearch) },
  { path: '/germplasm-comparison', element: wrap(GermplasmComparison) },
  { path: '/germplasmattributes', element: wrap(GermplasmAttributes) },
  { path: '/attributevalues', element: wrap(GermplasmAttributeValues) },
  { path: '/germplasm-collection', element: wrap(GermplasmCollection) },
  { path: '/collections', element: wrap(GermplasmCollection) },
];
