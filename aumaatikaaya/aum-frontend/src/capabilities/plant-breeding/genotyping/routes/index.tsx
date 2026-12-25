import { lazy, Suspense } from 'react';
import type { RouteObject } from 'react-router-dom';
import { ProtectedRoute } from '@/components/ProtectedRoute';

const Layout = lazy(() => import('@/components/Layout').then((m) => ({ default: m.Layout })));

function wrap(C: React.LazyExoticComponent<React.ComponentType> | React.ComponentType) {
  const Comp = C as React.ComponentType;
  return (
    <ProtectedRoute>
      <Suspense fallback={<div>Loading</div>}>
        <Layout>
          <Suspense fallback={<div>Loading</div>}>
            <Comp />
          </Suspense>
        </Layout>
      </Suspense>
    </ProtectedRoute>
  );
}

const GenomicsViewerPage = lazy(() => import('../viewer/GenomicsViewerPage').then((m) => ({ default: m.default })));
const Samples = lazy(() => import('../ui/pages/Samples').then((m) => ({ default: m.Samples })));
const SampleForm = lazy(() => import('../ui/pages/SampleForm').then((m) => ({ default: m.SampleForm })));
const SampleDetail = lazy(() => import('../ui/pages/SampleDetail').then((m) => ({ default: m.SampleDetail })));
const SampleTracking = lazy(() => import('../ui/pages/SampleTracking').then((m) => ({ default: m.SampleTracking })));
const Calls = lazy(() => import('../ui/pages/Calls').then((m) => ({ default: m.Calls })));
const Plates = lazy(() => import('../ui/pages/Plates').then((m) => ({ default: m.Plates })));
const References = lazy(() => import('../ui/pages/References').then((m) => ({ default: m.References })));
const VendorOrders = lazy(() => import('../ui/pages/VendorOrders').then((m) => ({ default: m.VendorOrders })));

export const genotypingRoutes: RouteObject[] = [
  { path: '/viewer', element: wrap(GenomicsViewerPage) },
  { path: '/samples', element: wrap(Samples) },
  { path: '/samples/new', element: wrap(SampleForm) },
  { path: '/samples/:id', element: wrap(SampleDetail) },
  { path: '/samples/:id/edit', element: wrap(SampleForm) },
  { path: '/sample-tracking', element: wrap(SampleTracking) },
  { path: '/calls', element: wrap(Calls) },
  { path: '/plates', element: wrap(Plates) },
  { path: '/references', element: wrap(References) },
  { path: '/vendororders', element: wrap(VendorOrders) },
];
