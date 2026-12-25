/**
 * Crop Protection routes — capability-owned (R3-A).
 * Owns the user-facing crop-protection workflow routes.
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

const PestMonitor = lazy(() => import('../pages/PestMonitor').then((m) => ({ default: m.PestMonitor })));
const DiseaseAtlas = lazy(() => import('../pages/DiseaseAtlas').then((m) => ({ default: m.DiseaseAtlas })));
const DiseaseResistance = lazy(() => import('../pages/DiseaseResistance').then((m) => ({ default: m.DiseaseResistance })));
const AbioticStress = lazy(() => import('../pages/AbioticStress').then((m) => ({ default: m.AbioticStress })));
const PestObservations = lazy(() => import('../pages/PestObservations').then((m) => ({ default: m.PestObservations })));
const DiseaseRiskForecast = lazy(() => import('../pages/DiseaseRiskForecast').then((m) => ({ default: m.DiseaseRiskForecastPage })));
const SprayApplication = lazy(() => import('../pages/SprayApplication').then((m) => ({ default: m.SprayApplication })));
const IPMStrategies = lazy(() => import('../pages/IPMStrategies').then((m) => ({ default: m.IPMStrategies })));

export const cropProtectionRoutes: RouteObject[] = [
  { path: '/pest-monitor', element: wrap(PestMonitor) },
  { path: '/disease-atlas', element: wrap(DiseaseAtlas) },
  { path: '/disease-resistance', element: wrap(DiseaseResistance) },
  { path: '/abiotic-stress', element: wrap(AbioticStress) },
  { path: '/crop-protection/pest-observations', element: wrap(PestObservations) },
  { path: '/crop-protection/disease-risk-forecast', element: wrap(DiseaseRiskForecast) },
  { path: '/crop-protection/spray-applications', element: wrap(SprayApplication) },
  { path: '/crop-protection/ipm-strategies', element: wrap(IPMStrategies) },
];
