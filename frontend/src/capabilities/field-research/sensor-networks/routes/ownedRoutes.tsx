/**
 * Sensor Networks routes — capability-owned (R3-A).
 * Owns the user-facing field sensor network workflow routes.
 * D5-sensor: migrated 5 workflow routes from future.tsx (2026-08-30).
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

const SensorDashboard = lazy(() => import('../pages/SensorDashboard').then((m) => ({ default: m.SensorDashboard })));
const Devices = lazy(() => import('../pages/Devices'));
const LiveData = lazy(() => import('../pages/LiveData'));
const Alerts = lazy(() => import('../pages/Alerts'));

export const sensorNetworksRoutes: RouteObject[] = [
  { path: '/sensor-networks', element: wrap(SensorDashboard) },
  { path: '/sensor-networks/dashboard', element: wrap(SensorDashboard) },
  { path: '/sensor-networks/aggregates', element: wrap(SensorDashboard) },
  // D5-sensor: workflow routes migrated from future.tsx
  { path: '/sensor-networks/devices', element: wrap(Devices) },
  { path: '/sensor-networks/live', element: wrap(LiveData) },
  { path: '/sensor-networks/alerts', element: wrap(Alerts) },
  { path: '/sensor-networks/telemetry', element: wrap(LiveData) }, // reuses LiveData
  { path: '/sensor-networks/environment-link', element: wrap(Devices) }, // reuses Devices
];
