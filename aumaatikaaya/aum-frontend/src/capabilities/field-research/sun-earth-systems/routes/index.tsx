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

const SunEarthDashboard = lazy(() => import('../pages/Dashboard').then((m) => ({ default: m.default || m.Dashboard })));
const SunEarthSolarActivity = lazy(() => import('../pages/SolarActivity').then((m) => ({ default: m.default || m.SolarActivity })));
const SunEarthPhotoperiod = lazy(() => import('../pages/Photoperiod').then((m) => ({ default: m.default || m.Photoperiod })));
const SunEarthUVIndex = lazy(() => import('../pages/UVIndex').then((m) => ({ default: m.default || m.UVIndex })));

export const sunEarthSystemsRoutes: RouteObject[] = [
  { path: '/sun-earth-systems', element: wrap(SunEarthDashboard) },
  { path: '/sun-earth-systems/dashboard', element: wrap(SunEarthDashboard) },
  { path: '/sun-earth-systems/solar-activity', element: wrap(SunEarthSolarActivity) },
  { path: '/sun-earth-systems/photoperiod', element: wrap(SunEarthPhotoperiod) },
  { path: '/sun-earth-systems/uv-index', element: wrap(SunEarthUVIndex) },
];

export default sunEarthSystemsRoutes;
