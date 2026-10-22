/**
 * Crop Intelligence routes — capability-owned (R3-A).
 * Owns the user-facing crop-intelligence workflow routes.
 */
import { lazy, Suspense } from 'react';
import type { RouteObject } from 'react-router-dom';
import { ProtectedRoute } from '@/components/ProtectedRoute';

const Layout = lazy(() => import('@/components/Layout').then((m) => ({ default: m.Layout })));

function wrap(C: React.LazyExoticComponent<React.ComponentType> | React.ComponentType) {
  const Comp = C as React.ComponentType;
  return (
    <ProtectedRoute>
      <Suspense fallback={null}>
        <Layout>
          <Suspense fallback={<div className="p-8 text-center">Loading...</div>}>
            <Comp />
          </Suspense>
        </Layout>
      </Suspense>
    </ProtectedRoute>
  );
}

const CropHealthDashboard = lazy(() => import('../pages/CropHealthDashboard').then((m) => ({ default: m.CropHealthDashboard })));
const YieldPredictor = lazy(() => import('../pages/YieldPredictor').then((m) => ({ default: m.YieldPredictor })));
const FertilizerCalculator = lazy(() => import('../pages/FertilizerCalculator').then((m) => ({ default: m.FertilizerCalculator })));

export const cropIntelligenceRoutes: RouteObject[] = [
  { path: '/crop-health', element: wrap(CropHealthDashboard) },
  { path: '/yield-predictor', element: wrap(YieldPredictor) },
  { path: '/fertilizer', element: wrap(FertilizerCalculator) },
];
