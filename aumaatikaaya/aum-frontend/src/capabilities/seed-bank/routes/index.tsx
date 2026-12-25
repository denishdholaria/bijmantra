/**
 * Seed-Bank routes — capability-owned.
 * Ownership: capabilities/seed-bank/routes
 * Migrated from divisions/seed-bank/routes.tsx:1 (clear ownership, per OWNERSHIP_MAP.md:1)
 * Accession-search (ambiguous) remains behind divisions shim.
 */

import { lazy, Suspense } from 'react';
import { Navigate, useLocation, type RouteObject } from 'react-router-dom';
import { lotBookmarks, lotBookmarkPath, type LotDestination } from '../lotBookmarks';
import { ProtectedRoute } from '@/components/ProtectedRoute';
import { CapabilityProtectedRoute } from '@/components/CapabilityProtectedRoute';

const Layout = lazy(() => import('@/components/Layout').then((m) => ({ default: m.Layout })));

// Germplasm accession passport capability ID for cross-capability authorization.
// Seed-bank UI routes that invoke germplasm passport operations (MCPD, accession detail)
// use this capability gate per R1 decision (ADR-004) and backend capability ownership.
const ACCESSION_PASSPORT_CAPABILITY_ID = 'germplasm_global_seed_registry.accession_passport';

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

function wrapCapability(
  C: React.LazyExoticComponent<React.ComponentType> | React.ComponentType,
  options: { capabilityId: string; requiredPermission: string; requiredDataScopes?: string[] },
) {
  const Comp = C as React.ComponentType;
  return (
    <ProtectedRoute>
      <CapabilityProtectedRoute
        capabilityId={options.capabilityId}
        requiredPermission={options.requiredPermission}
        requiredDataScopes={options.requiredDataScopes}
      >
        <Suspense fallback={<div className="h-screen w-screen flex items-center justify-center">Loading Layout...</div>}>
          <Layout>
            <Suspense fallback={<div className="p-8 text-center">Loading Content...</div>}>
              <Comp />
            </Suspense>
          </Layout>
        </Suspense>
      </CapabilityProtectedRoute>
    </ProtectedRoute>
  );
}

// Lazy pages — clear ownership (per OWNERSHIP_MAP.md)
const SeedBankDashboard = lazy(() => import('../ui/pages/Dashboard').then((m) => ({ default: m.default || m.Dashboard })));
const VaultManagement = lazy(() => import('../ui/pages/VaultManagement').then((m) => ({ default: m.default || m.VaultManagement })));
const VaultMonitoring = lazy(() => import('../ui/pages/VaultMonitoring').then((m) => ({ default: m.default || m.VaultMonitoring })));
const Accessions = lazy(() => import('../ui/pages/Accessions').then((m) => ({ default: m.default || m.Accessions })));
const AccessionNew = lazy(() => import('../ui/pages/AccessionNew').then((m) => ({ default: m.default || m.AccessionNew })));
const AccessionDetail = lazy(() => import('../ui/pages/AccessionDetail').then((m) => ({ default: m.default || m.AccessionDetail })));
const AccessionImport = lazy(() => import('../ui/pages/AccessionImport'));
const Conservation = lazy(() => import('../ui/pages/Conservation').then((m) => ({ default: m.default || m.Conservation })));
const GermplasmExchange = lazy(() => import('../ui/pages/GermplasmExchange').then((m) => ({ default: m.default || m.GermplasmExchange })));
const ViabilityTesting = lazy(() => import('../ui/pages/ViabilityTesting').then((m) => ({ default: m.default || m.ViabilityTesting })));
const RegenerationPlanning = lazy(() => import('../ui/pages/RegenerationPlanning').then((m) => ({ default: m.default || m.RegenerationPlanning })));
const MCPDExchange = lazy(() => import('../ui/pages/MCPDExchange').then((m) => ({ default: m.default })));
const GRINSearch = lazy(() => import('../ui/pages/GRINSearch').then((m) => ({ default: m.default })));
const TaxonomyValidator = lazy(() => import('../ui/pages/TaxonomyValidator').then((m) => ({ default: m.default })));
const MTAManagement = lazy(() => import('../ui/pages/MTAManagement').then((m) => ({ default: m.default || m.MTAManagement })));
const OfflineDataEntry = lazy(() => import('../ui/pages/OfflineDataEntry').then((m) => ({ default: m.default || m.OfflineDataEntry })));
const SeedInventory = lazy(() => import('../ui/pages/SeedInventory').then((m) => ({ default: m.SeedInventory })));
const SeedRequest = lazy(() => import('../ui/pages/SeedRequest').then((m) => ({ default: m.SeedRequest })));

const ResearchSeedLots = lazy(() => import('../ui/pages/SeedLotCatalog'));
const RegisterSeedLot = lazy(() => import('../ui/pages/RegisterSeedLot'));

function LotBookmark({ destination }: { destination: LotDestination }) {
  const { pathname, search, hash } = useLocation();
  return <Navigate replace to={{ pathname: lotBookmarkPath(pathname, destination), search, hash }}
    state={destination === 'correction' ? { explainLotCorrection: true } : null} />;
}

function bookmark(path: string, destination: LotDestination): RouteObject {
  return { path, element: <ProtectedRoute><LotBookmark destination={destination} /></ProtectedRoute> };
}

export const seedBankRoutes: RouteObject[] = [
  { path: '/seed-bank/lots', element: wrap(ResearchSeedLots) },
  { path: '/seed-bank/lots/new', element: wrap(RegisterSeedLot) },
  { path: '/seed-bank/lots/:lotId', element: wrap(ResearchSeedLots) },
  ...lotBookmarks.map(([path, destination]) => bookmark(path, destination)),
  { path: '/seed-bank', element: wrap(SeedBankDashboard) },
  { path: '/seed-bank/dashboard', element: wrap(SeedBankDashboard) },
  { path: '/seed-bank/vault', element: wrap(VaultManagement) },
  { path: '/seed-bank/accessions', element: wrap(Accessions) },
  { path: '/seed-bank/accessions/new', element: wrap(AccessionNew) },
  { path: '/seed-bank/accessions/import', element: wrap(AccessionImport) },
  { path: '/seed-bank/accessions/:id', element: wrap(AccessionDetail) },
  { path: '/seed-bank/conservation', element: wrap(Conservation) },
  { path: '/seed-bank/exchange', element: wrap(GermplasmExchange) },
  { path: '/seed-bank/viability', element: wrap(ViabilityTesting) },
  { path: '/seed-bank/regeneration', element: wrap(RegenerationPlanning) },
  { path: '/seed-bank/mcpd', element: wrapCapability(MCPDExchange, {
    capabilityId: ACCESSION_PASSPORT_CAPABILITY_ID,
    requiredPermission: 'germplasm.read',
    requiredDataScopes: ['organization', 'accession'],
  }) },
  { path: '/seed-bank/grin', element: wrap(GRINSearch) },
  { path: '/seed-bank/taxonomy', element: wrap(TaxonomyValidator) },
  { path: '/seed-bank/mta', element: wrap(MTAManagement) },
  { path: '/seed-bank/monitoring', element: wrap(VaultMonitoring) },
  { path: '/seed-bank/offline', element: wrap(OfflineDataEntry) },
  { path: '/seed-bank/inventory', element: wrap(SeedInventory) },
  { path: '/inventory', element: wrap(SeedInventory) },
  { path: '/seed-bank/grin-search', element: wrap(GRINSearch) },
  { path: '/seedrequest', element: wrap(SeedRequest) },
];
