import { lazy, Suspense } from 'react';
import type { RouteObject } from 'react-router-dom';
import { ProtectedRoute } from '@/components/ProtectedRoute';

const Layout = lazy(() => import('@/components/Layout').then((m) => ({ default: m.Layout })));

function wrap(C: any) {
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

const BreedingSimulator = lazy(() => import('../ui/pages/BreedingSimulator').then((m) => ({ default: m.BreedingSimulator })));
const SpeedBreeding = lazy(() => import('../ui/pages/SpeedBreeding').then((m) => ({ default: m.SpeedBreeding })));
const DoubledHaploid = lazy(() => import('../ui/pages/DoubledHaploid').then((m) => ({ default: m.DoubledHaploid })));
const BreedingValues = lazy(() => import('../ui/pages/BreedingValues').then((m) => ({ default: m.BreedingValues })));
const BreedingValueCalculator = lazy(() => import('../ui/pages/BreedingValueCalculator').then((m) => ({ default: m.BreedingValueCalculator })));
const BreedingPipeline = lazy(() => import('../ui/pages/BreedingPipeline').then((m) => ({ default: m.BreedingPipeline })));

export const simulationRoutes: RouteObject[] = [
  { path: '/breeding-simulator', element: wrap(BreedingSimulator) },
  { path: '/speed-breeding', element: wrap(SpeedBreeding) },
  { path: '/doubled-haploid', element: wrap(DoubledHaploid) },
  { path: '/breeding-values', element: wrap(BreedingValues) },
  { path: '/breeding-value-calculator', element: wrap(BreedingValueCalculator) },
  { path: '/pipeline', element: wrap(BreedingPipeline) },
  { path: '/analysis/breeding-simulator', element: wrap(BreedingSimulator) },
];
