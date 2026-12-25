/**
 * Commercial Division - Routes
 *
 * Division 6: Traceability, licensing, DUS testing, and ERP integration.
 * Status: Active
 */

import { lazy, Suspense } from 'react';
import { RouteObject } from 'react-router-dom';
import { ProtectedRoute } from '@/components/ProtectedRoute';

const Layout = lazy(() => import('@/components/Layout').then(m => ({ default: m.Layout })));

const wrap = (Component: React.LazyExoticComponent<any> | React.ComponentType) => (
  <ProtectedRoute>
    <Suspense fallback={null}>
      <Layout>
        <Suspense fallback={<div className="p-8 text-center">Loading...</div>}>
          <Component />
        </Suspense>
      </Layout>
    </Suspense>
  </ProtectedRoute>
);

const Dashboard = lazy(() => import('../pages/Dashboard'));
const DUSTrials = lazy(() => import('../pages/DUSTrials'));
const DUSCrops = lazy(() => import('../pages/DUSCrops'));
const DUSTrialDetail = lazy(() => import('../pages/DUSTrialDetail'));
const MarketAnalysis = lazy(() => import('../ui/pages/MarketAnalysis').then(m => ({ default: m.MarketAnalysis })));
const TraceabilityTimeline = lazy(() => import('../ui/components/ledger/TraceabilityTimeline').then((m: any) => ({ default: m.default || m.TraceabilityTimeline })));

/**
 * Commercial Division Routes
 * Absolute paths — this module is composed at the router root (§21).
 */
export const commercialRoutes: RouteObject[] = [
  { path: '/commercial', element: <Dashboard /> },
  { path: '/commercial/dashboard', element: <Dashboard /> },
  { path: '/commercial/dus', element: <DUSTrials /> },
  { path: '/commercial/dus/crops', element: <DUSCrops /> },
  { path: '/commercial/dus/trials/:trialId', element: <DUSTrialDetail /> },
  { path: '/dashboard', element: wrap(Dashboard) },
  { path: '/market-analysis', element: wrap(MarketAnalysis) },
  { path: '/commercial/dus-trials', element: wrap(DUSTrials) },
  { path: '/commercial/dus-crops', element: wrap(DUSCrops) },
  { path: '/commercial/dus-trials/:id', element: wrap(DUSTrialDetail) },
  { path: '/traceability', element: wrap(TraceabilityTimeline) },
];

export default commercialRoutes;
