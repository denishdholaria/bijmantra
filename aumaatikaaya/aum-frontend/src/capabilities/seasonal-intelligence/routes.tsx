import { lazy, Suspense } from 'react';
import type { RouteObject } from 'react-router-dom';
import { ProtectedRoute } from '@/components/ProtectedRoute';

const Layout = lazy(() =>
  import('@/components/Layout').then((module) => ({ default: module.Layout })),
);
const LivingOrrery = lazy(() => import('./ui/LivingOrrery'));

function wrap(component: React.LazyExoticComponent<React.ComponentType>) {
  const Component = component;
  return (
    <ProtectedRoute>
      <Suspense fallback={<div className="p-8 text-center">Opening the seasonal instrument…</div>}>
        <Layout>
          <Suspense fallback={<div className="p-8 text-center">Calibrating the instrument…</div>}>
            <Component />
          </Suspense>
        </Layout>
      </Suspense>
    </ProtectedRoute>
  );
}

export const seasonalIntelligenceRoutes: RouteObject[] = [
  {
    path: '/seasonal-intelligence',
    element: wrap(LivingOrrery),
  },
];
