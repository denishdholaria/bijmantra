import { lazy, Suspense } from 'react';
import { RouteObject } from 'react-router-dom';
import { CapabilityProtectedRoute } from '@/components/CapabilityProtectedRoute';
import { ProtectedRoute } from '@/components/ProtectedRoute';
import { seedOperationsRoutes } from '@/capabilities/seed-operations/routes';
// Lazy Layout import to prevent circular dependency
const Layout = lazy(() => import('@/components/Layout').then(m => ({ default: m.Layout })));

// Seed Commerce division pages

// Seed Bank Division
const SeedBankDashboard = lazy(() => import('@/capabilities/seed-bank/ui/pages/Dashboard'));
const SeedBankVault = lazy(() => import('@/capabilities/seed-bank/ui/pages/VaultManagement'));
const SeedBankAccessions = lazy(() => import('@/capabilities/seed-bank/ui/pages/SeedBankAccessionSearch').then(m => ({ default: m.SeedBankAccessionSearch })));
const SeedBankAccessionNew = lazy(() => import('@/capabilities/seed-bank/ui/pages/AccessionNew'));
const SeedBankAccessionDetail = lazy(() => import('@/capabilities/seed-bank/ui/pages/AccessionDetail'));
const SeedBankConservation = lazy(() => import('@/capabilities/seed-bank/ui/pages/Conservation'));
const SeedBankExchange = lazy(() => import('@/capabilities/seed-bank/ui/pages/GermplasmExchange'));
const SeedBankViability = lazy(() => import('@/capabilities/seed-bank/ui/pages/ViabilityTesting'));
const SeedBankRegeneration = lazy(() => import('@/capabilities/seed-bank/ui/pages/RegenerationPlanning'));
const SeedBankTaxonomy = lazy(() => import('@/capabilities/seed-bank/ui/pages/TaxonomyValidator'));
const SeedBankMTA = lazy(() => import('@/capabilities/seed-bank/ui/pages/MTAManagement'));
const SeedBankVaultMonitoring = lazy(() => import('@/capabilities/seed-bank/ui/pages/VaultMonitoring'));
const SeedBankOfflineEntry = lazy(() => import('@/capabilities/seed-bank/ui/pages/OfflineDataEntry'));

const TraceabilityTimeline = lazy(() => import('@/components/ledger/TraceabilityTimeline').then((m) => ({ default: m.TraceabilityTimeline })));

// Helper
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

const wrapCapability = (
  Component: React.LazyExoticComponent<any> | React.ComponentType,
  options: {
    capabilityId: string;
    requiredPermission: string;
    requiredDataScopes?: string[];
  },
) => (
  <ProtectedRoute>
    <CapabilityProtectedRoute
      capabilityId={options.capabilityId}
      requiredPermission={options.requiredPermission}
      requiredDataScopes={options.requiredDataScopes}
    >
      <Suspense fallback={null}>
        <Layout>
          <Suspense fallback={<div className="p-8 text-center">Loading...</div>}>
            <Component />
          </Suspense>
        </Layout>
      </Suspense>
    </CapabilityProtectedRoute>
  </ProtectedRoute>
);

const accessionPassportRouteAccess = {
  capabilityId: 'germplasm_global_seed_registry.accession_passport',
  requiredPermission: 'germplasm.read',
  requiredDataScopes: ['organization', 'accession'],
};

const legacySeedOpsAliasRoutes: RouteObject[] = seedOperationsRoutes
  .filter((route) => route.path?.startsWith('/seed-operations'))
  .map((route) => ({
    ...route,
    path: route.path?.replace('/seed-operations', '/seed-ops'),
  }));

export const seedOpsRoutes: RouteObject[] = [
  // Legacy seed-ops aliases (canonical /seed-operations/* now owned by
  // capabilities/seed-operations/routes; aliases preserved for compatibility)
  ...legacySeedOpsAliasRoutes,

  { path: '/traceability', element: wrap(TraceabilityTimeline) },

  // Seed Bank
  { path: '/seed-bank', element: wrap(SeedBankDashboard) },
  { path: '/seed-bank/dashboard', element: wrap(SeedBankDashboard) },
  { path: '/seed-bank/vault', element: wrap(SeedBankVault) },
  { path: '/seed-bank/accessions', element: wrapCapability(SeedBankAccessions, accessionPassportRouteAccess) },
  { path: '/seed-bank/accessions/new', element: wrapCapability(SeedBankAccessionNew, accessionPassportRouteAccess) },
  { path: '/seed-bank/accessions/:id', element: wrapCapability(SeedBankAccessionDetail, accessionPassportRouteAccess) },
  { path: '/seed-bank/conservation', element: wrap(SeedBankConservation) },
  { path: '/seed-bank/exchange', element: wrap(SeedBankExchange) },
  { path: '/seed-bank/viability', element: wrap(SeedBankViability) },
  { path: '/seed-bank/regeneration', element: wrap(SeedBankRegeneration) },
  { path: '/seed-bank/taxonomy', element: wrap(SeedBankTaxonomy) },
  { path: '/seed-bank/mta', element: wrap(SeedBankMTA) },
  { path: '/seed-bank/monitoring', element: wrap(SeedBankVaultMonitoring) },
  { path: '/seed-bank/offline', element: wrap(SeedBankOfflineEntry) },
];
