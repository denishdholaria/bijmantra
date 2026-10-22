
import { lazy, Suspense } from 'react';
import type { RouteObject } from 'react-router-dom';
import { ProtectedRoute } from '@/components/ProtectedRoute';
const Layout = lazy(() => import('@/components/Layout').then((m) => ({ default: m.Layout })));
function wrap(C: any){ const Comp=C as React.ComponentType; return (<ProtectedRoute><Suspense fallback={<div>Loading</div>}><Layout><Suspense fallback={<div>Loading</div>}><Comp /></Suspense></Layout></Suspense></ProtectedRoute>); }
const SoilAnalysis = lazy(() => import('../ui/pages/SoilAnalysis').then((m) => ({ default: m.SoilAnalysis })));
export const soilRoutes: RouteObject[] = [{ path: '/soil-analysis', element: wrap(SoilAnalysis) }];
