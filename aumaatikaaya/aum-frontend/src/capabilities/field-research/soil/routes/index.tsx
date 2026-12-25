import { lazy, Suspense } from 'react';
import type { RouteObject } from 'react-router-dom';
import { ProtectedRoute } from '@/components/ProtectedRoute';
const Layout = lazy(() => import('@/components/Layout').then((m) => ({ default: m.Layout })));
function wrap(C: any){ const Comp=C as React.ComponentType; return (<ProtectedRoute><Suspense fallback={<div>Loading</div>}><Layout><Suspense fallback={<div>Loading</div>}><Comp /></Suspense></Layout></Suspense></ProtectedRoute>); }
const SoilAnalysis = lazy(() => import('../ui/pages/SoilAnalysis').then((m) => ({ default: m.SoilAnalysis })));
const NutrientDashboard = lazy(() => import('@/capabilities/field-research/soil-nutrients/pages/Dashboard').then((m) => ({ default: m.Dashboard })));
const SoilTests = lazy(() => import('@/capabilities/field-research/soil-nutrients/pages/SoilTests').then((m) => ({ default: m.SoilTests })));
const SoilHealth = lazy(() => import('@/capabilities/field-research/soil-nutrients/pages/SoilHealth').then((m) => ({ default: m.SoilHealth })));
const NutrientCalculator = lazy(() => import('@/capabilities/field-research/soil-nutrients/pages/NutrientCalculator').then((m) => ({ default: m.NutrientCalculator })));
const CarbonTracker = lazy(() => import('@/capabilities/field-research/soil-nutrients/pages/CarbonTracker').then((m) => ({ default: m.CarbonTracker })));
export const soilRoutes: RouteObject[] = [
  { path: '/soil-analysis', element: wrap(SoilAnalysis) },
  { path: '/soil-nutrients', element: <NutrientDashboard /> },
  { path: '/soil-nutrients/dashboard', element: <NutrientDashboard /> },
  { path: '/soil-nutrients/soil-tests', element: <SoilTests /> },
  { path: '/soil-nutrients/soil-health', element: <SoilHealth /> },
  { path: '/soil-nutrients/prescriptions', element: <NutrientCalculator /> },
  { path: '/soil-nutrients/carbon', element: <CarbonTracker /> },
];
