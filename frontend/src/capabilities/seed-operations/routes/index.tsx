/**
 * Seed Operations — capability-owned routes.
 * Ownership: capabilities/seed-operations/routes
 */

import { lazy, Suspense } from 'react';
import { RouteObject } from 'react-router-dom';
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

const Dashboard = lazy(() => import('../ui/pages/Dashboard'));
const LabSamples = lazy(() => import('../ui/pages/LabSamples'));
const LabTesting = lazy(() => import('../ui/pages/LabTesting'));
const Certificates = lazy(() => import('../ui/pages/Certificates'));
const QualityGate = lazy(() => import('../ui/pages/QualityGate'));
const ProcessingBatches = lazy(() => import('../ui/pages/ProcessingBatches'));
const ProcessingStages = lazy(() => import('../ui/pages/ProcessingStages'));
const SeedLots = lazy(() => import('../ui/pages/SeedLots').then((m) => ({ default: m.SeedLots })));
const Warehouse = lazy(() => import('../ui/pages/Warehouse'));
const StockAlerts = lazy(() => import('../ui/pages/StockAlerts'));
const CreateDispatch = lazy(() => import('../ui/pages/CreateDispatch'));
const DispatchHistory = lazy(() => import('../ui/pages/DispatchHistory'));
const Firms = lazy(() => import('../ui/pages/Firms'));
const TrackLot = lazy(() => import('../ui/pages/TrackLot'));
const Lineage = lazy(() => import('../ui/pages/Lineage'));
const Varieties = lazy(() => import('../ui/pages/Varieties'));
const Agreements = lazy(() => import('../ui/pages/Agreements'));
const SeedLotDetail = lazy(() => import('../ui/pages/SeedLotDetail').then((m) => ({ default: m.SeedLotDetail })));
const SeedLotForm = lazy(() => import('../ui/pages/SeedLotForm').then((m) => ({ default: m.SeedLotForm })));
const GeneBank = lazy(() => import('../ui/pages/GeneBank').then((m) => ({ default: m.GeneBank })));
const BarcodeManagement = lazy(() => import('../ui/pages/BarcodeManagement'));
const BarcodeScanner = lazy(() => import('../ui/components/BarcodeScanner').then((m) => ({ default: m.BarcodeScanner })));

export const seedOperationsRoutes: RouteObject[] = [
  { path: '/seed-operations', element: wrap(Dashboard) },
  { path: '/seed-operations/dashboard', element: wrap(Dashboard) },
  { path: '/seed-operations/samples', element: wrap(LabSamples) },
  { path: '/seed-operations/testing', element: wrap(LabTesting) },
  { path: '/seed-operations/certificates', element: wrap(Certificates) },
  { path: '/seed-operations/quality-gate', element: wrap(QualityGate) },
  { path: '/seed-operations/batches', element: wrap(ProcessingBatches) },
  { path: '/seed-operations/stages', element: wrap(ProcessingStages) },
  { path: '/seed-operations/lots', element: wrap(SeedLots) },
  { path: '/seed-operations/warehouse', element: wrap(Warehouse) },
  { path: '/seed-operations/alerts', element: wrap(StockAlerts) },
  { path: '/seed-operations/dispatch', element: wrap(CreateDispatch) },
  { path: '/seed-operations/dispatch-history', element: wrap(DispatchHistory) },
  { path: '/seed-operations/firms', element: wrap(Firms) },
  { path: '/seed-operations/track', element: wrap(TrackLot) },
  { path: '/seed-operations/lineage', element: wrap(Lineage) },
  { path: '/seed-operations/varieties', element: wrap(Varieties) },
  { path: '/seed-operations/agreements', element: wrap(Agreements) },
  { path: '/seedlots', element: wrap(SeedLots) },
  { path: '/seedlots/new', element: wrap(SeedLotForm) },
  { path: '/seedlots/:id', element: wrap(SeedLotDetail) },
  { path: '/seedlots/:id/edit', element: wrap(SeedLotForm) },
  { path: '/genebank', element: wrap(GeneBank) },
  { path: '/barcode', element: wrap(BarcodeManagement) },
  { path: '/scanner', element: wrap(BarcodeScanner) },
];

export default seedOperationsRoutes;
