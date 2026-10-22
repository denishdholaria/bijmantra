/**
 * Trials routes — capability-owned.
 * Ownership: capabilities/trials/routes
 */

import { lazy, Suspense } from 'react';
import type { RouteObject } from 'react-router-dom';
import { ProtectedRoute } from '@/components/ProtectedRoute';

const Layout = lazy(() => import('@/components/Layout').then((m) => ({ default: m.Layout })));

function wrap(C: React.LazyExoticComponent<React.ComponentType> | React.ComponentType) {
  const Comp = C as React.ComponentType;
  return (
    <ProtectedRoute>
      <Suspense fallback={<div className="h-screen w-screen flex items-center justify-center">Loading Layout...</div>}>
        <Layout>
          <Suspense fallback={<div className="p-8 text-center">Loading Content...</div>}>
            <Comp />
          </Suspense>
        </Layout>
      </Suspense>
    </ProtectedRoute>
  );
}

const TrialDesign = lazy(() => import('../ui/pages/TrialDesign').then((m) => ({ default: m.TrialDesign })));
const TrialNetwork = lazy(() => import('../ui/pages/TrialNetwork').then((m) => ({ default: m.TrialNetwork })));
const TrialPlanning = lazy(() => import('../ui/pages/TrialPlanning').then((m) => ({ default: m.TrialPlanning })));
const TrialSummary = lazy(() => import('../ui/pages/TrialSummary').then((m) => ({ default: m.TrialSummary })));
const TrialComparison = lazy(() => import('../ui/pages/TrialComparison').then((m) => ({ default: m.TrialComparison })));
const ExperimentDesigner = lazy(() => import('../ui/pages/ExperimentDesigner').then((m) => ({ default: m.ExperimentDesigner })));
const StabilityAnalysis = lazy(() => import('../ui/pages/StabilityAnalysis').then((m) => ({ default: m.StabilityAnalysis })));
const TrialSetup = lazy(() => import('../ui/pages/TrialSetup').then((m) => ({ default: m.TrialSetup })));
const TrialStudies = lazy(() => import('../ui/pages/TrialStudies').then((m) => ({ default: m.TrialStudies })));

export const trialsRoutes: RouteObject[] = [
  { path: '/trialdesign', element: wrap(TrialDesign) },
  { path: '/trial-network', element: wrap(TrialNetwork) },
  { path: '/trialplanning', element: wrap(TrialPlanning) },
  { path: '/trial-summary', element: wrap(TrialSummary) },
  { path: '/trial-comparison', element: wrap(TrialComparison) },
  { path: '/experiment-designer', element: wrap(ExperimentDesigner) },
  { path: '/stability-analysis', element: wrap(StabilityAnalysis) },
  { path: '/trial-setup', element: wrap(TrialSetup) },
  { path: '/trial-studies', element: wrap(TrialStudies) },
];
