import { lazy, Suspense } from 'react';
import type { RouteObject } from 'react-router-dom';
import { ProtectedRoute } from '@/components/ProtectedRoute';
import { CapabilityProtectedRoute } from '@/components/CapabilityProtectedRoute';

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

function wrapCapability(
  Component: React.LazyExoticComponent<React.ComponentType> | React.ComponentType,
  options: { capabilityId: string; requiredPermission: string; requiredDataScopes?: string[] },
) {
  const Comp = Component as React.ComponentType;
  return (
    <ProtectedRoute>
      <CapabilityProtectedRoute
        capabilityId={options.capabilityId}
        requiredPermission={options.requiredPermission}
        requiredDataScopes={options.requiredDataScopes}
      >
        <Suspense fallback={null}>
          <Layout>
            <Suspense fallback={<div className="p-8 text-center">Loading...</div>}>
              <Comp />
            </Suspense>
          </Layout>
        </Suspense>
      </CapabilityProtectedRoute>
    </ProtectedRoute>
  );
}

const DataDictionary = lazy(() => import('../ui/pages/DataDictionary').then((m) => ({ default: m.DataDictionary })));
const SpaceResearchDashboard = lazy(() => import('../space-research/pages/Dashboard').then((m) => ({ default: m.default || m.SpaceResearchDashboard })));
const SpaceResearchCrops = lazy(() => import('../space-research/pages/SpaceCrops').then((m) => ({ default: m.default || m.SpaceCrops })));
const SpaceResearchRadiation = lazy(() => import('../space-research/pages/Radiation').then((m) => ({ default: m.default || m.Radiation })));
const SpaceResearchLifeSupport = lazy(() => import('../space-research/pages/LifeSupport').then((m) => ({ default: m.default || m.LifeSupport })));
const Reports = lazy(() => import('../ui/pages/Reports').then((m) => ({ default: m.Reports })));
const Glossary = lazy(() => import('../ui/pages/Glossary').then((m) => ({ default: m.Glossary })));
const KnowledgeGraphApp = lazy(() => import('../features/CapabilityApps').then((m) => ({ default: m.KnowledgeGraphApp })));
const ResearchAssetsApp = lazy(() => import('../features/CapabilityApps').then((m) => ({ default: m.ResearchAssetsApp })));
const FederatedAssetsApp = lazy(() => import('../features/CapabilityApps').then((m) => ({ default: m.FederatedAssetsApp })));
const CollaborationHub = lazy(() => import('../ui/pages/CollaborationHub').then((m) => ({ default: m.CollaborationHub })));
const AdvancedReports = lazy(() => import('../ui/pages/AdvancedReports').then((m) => ({ default: m.AdvancedReports })));
const DataVisualization = lazy(() => import('../ui/pages/DataVisualization').then((m) => ({ default: m.DataVisualization })));

export const knowledgeRoutes: RouteObject[] = [
  { path: '/data-dictionary', element: wrap(DataDictionary) },
  { path: '/space-research', element: wrap(SpaceResearchDashboard) },
  { path: '/space-research/dashboard', element: wrap(SpaceResearchDashboard) },
  { path: '/space-research/crops', element: wrap(SpaceResearchCrops) },
  { path: '/space-research/radiation', element: wrap(SpaceResearchRadiation) },
  { path: '/space-research/life-support', element: wrap(SpaceResearchLifeSupport) },
  { path: '/reports', element: wrap(Reports) },
  { path: '/glossary', element: wrap(Glossary) },
  { path: '/knowledge-graph', element: wrapCapability(KnowledgeGraphApp, {
    capabilityId: 'intelligence_fabric.knowledge_graph',
    requiredPermission: 'intelligence.knowledge_graph.read',
    requiredDataScopes: ['organization', 'asset', 'evidence'],
  }) },
  { path: '/knowledge/research-assets', element: wrapCapability(ResearchAssetsApp, {
    capabilityId: 'scientific_publishing_fair_exchange.research_asset_core',
    requiredPermission: 'research_assets.read',
    requiredDataScopes: ['organization'],
  }) },
  { path: '/data/federated-assets', element: wrapCapability(FederatedAssetsApp, {
    capabilityId: 'scientific_publishing_fair_exchange.research_asset_core',
    requiredPermission: 'research_assets.read',
    requiredDataScopes: ['organization'],
  }) },
  { path: '/knowledge/forums', element: wrap(CollaborationHub) },
  { path: '/collaboration', element: wrap(CollaborationHub) },
  { path: '/advanced-reports', element: wrap(AdvancedReports) },
  { path: '/visualization', element: wrap(DataVisualization) },
];

export default knowledgeRoutes;
