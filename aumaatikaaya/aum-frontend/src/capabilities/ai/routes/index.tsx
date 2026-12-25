import { lazy, Suspense } from 'react';
import { Navigate, RouteObject } from 'react-router-dom';
import { ProtectedRoute } from '@/components/ProtectedRoute';
import { LEGACY_REEVU_ROUTE } from '@/platform/ai-runtime/legacyReevu';

const Layout = lazy(() => import('@/components/Layout').then((m) => ({ default: m.Layout })));

const ReevuChat = lazy(() => import('../ui/pages/ReevuChat').then((m) => ({ default: m.ReevuChat })));
const ReevuCaseFiles = lazy(() => import('../ui/pages/ReevuCaseFiles').then((m) => ({ default: m.ReevuCaseFiles })));
const ReevuCaseDossier = lazy(() => import('../ui/pages/ReevuCaseDossier').then((m) => ({ default: m.ReevuCaseDossier })));
const TrialObservationLookup = lazy(() => import('../ui/pages/TrialObservationLookup').then((m) => ({ default: m.TrialObservationLookup })));
const SelectionEvidence = lazy(() => import('../ui/pages/SelectionEvidence').then((m) => ({ default: m.SelectionEvidence })));
const DevGuru = lazy(() => import('../ui/pages/DevGuru').then((m) => ({ default: m.DevGuru })));
const ChromeAI = lazy(() => import('../ui/pages/ChromeAI').then((m) => ({ default: m.ChromeAI })));
const InsightsDashboard = lazy(() => import('../ui/pages/InsightsDashboard'));
const ApexAnalytics = lazy(() => import('../ui/pages/ApexAnalytics'));
const PlantVision = lazy(() => import('../ui/pages/PlantVision').then((m) => ({ default: m.PlantVision })));
const PlantVisionStrategy = lazy(() => import('@/capabilities/plant-breeding/ui/pages/PlantVisionStrategy').then((m) => ({ default: m.PlantVisionStrategy })));
const VisionDashboard = lazy(() => import('../ui/pages/VisionDashboard').then((m) => ({ default: m.VisionDashboard })));
const Vision = lazy(() => import('../ui/pages/Vision').then((m) => ({ default: m.Vision })));
const VisionDatasets = lazy(() => import('../ui/pages/VisionDatasets').then((m) => ({ default: m.VisionDatasets })));
const VisionTraining = lazy(() => import('../ui/pages/VisionTraining').then((m) => ({ default: m.VisionTraining })));
const VisionRegistry = lazy(() => import('../ui/pages/VisionRegistry').then((m) => ({ default: m.VisionRegistry })));
const VisionAnnotate = lazy(() => import('../ui/pages/VisionAnnotate').then((m) => ({ default: m.VisionAnnotate })));
const DesignPreview = lazy(() => import('../ui/pages/DesignPreview').then((m) => ({ default: m.default || m.DesignPreview })));
const AISettings = lazy(() => import('../ui/pages/AISettings').then((m) => ({ default: m.AISettings })));
const AIDiagnostics = lazy(() => import('../ui/pages/AIDiagnostics').then((m) => ({ default: m.AIDiagnostics })));

function wrapInShellLayout(Component: React.LazyExoticComponent<any> | React.ComponentType) {
  return (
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
}

function wrapSuperuser(Component: React.LazyExoticComponent<any> | React.ComponentType) {
  return (
    <ProtectedRoute requireSuperuser>
      <Suspense fallback={null}>
        <Layout>
          <Suspense fallback={<div className="p-8 text-center">Loading...</div>}>
            <Component />
          </Suspense>
        </Layout>
      </Suspense>
    </ProtectedRoute>
  );
}

function wrapProtected(
  Component: React.LazyExoticComponent<any> | React.ComponentType,
  fallback: React.ReactNode = <div className="p-8 text-center">Loading...</div>,
) {
  return (
    <ProtectedRoute>
      <Suspense fallback={fallback}>
        <Component />
      </Suspense>
    </ProtectedRoute>
  );
}

const reevuFallback = (
  <div className="min-h-screen flex items-center justify-center">
    <div className="animate-spin h-8 w-8 border-4 border-emerald-500 border-t-transparent rounded-full" />
  </div>
);

export const aiRoutes: RouteObject[] = [
  // Assistants
  { path: '/reevu', element: wrapProtected(ReevuChat, reevuFallback) },
  { path: '/reevu/cases', element: wrapProtected(ReevuCaseFiles, reevuFallback) },
  { path: '/reevu/cases/:caseId', element: wrapProtected(ReevuCaseDossier, reevuFallback) },
  { path: '/reevu/trial-observations', element: wrapProtected(TrialObservationLookup, reevuFallback) },
  { path: '/reevu/selection-evidence', element: wrapProtected(SelectionEvidence, reevuFallback) },
  {
    path: LEGACY_REEVU_ROUTE,
    element: <Navigate to="/reevu" replace />,
  },
  { path: '/reeva', element: <Navigate to="/reevu" replace /> },
  // Vision — consolidated under /ai/vision
  { path: '/ai/vision', element: wrapInShellLayout(VisionDashboard) },
  { path: '/ai/vision/datasets', element: wrapInShellLayout(VisionDatasets) },
  { path: '/ai/vision/training', element: wrapInShellLayout(VisionTraining) },
  { path: '/ai/vision/registry', element: wrapInShellLayout(VisionRegistry) },
  { path: '/ai/vision/strategy', element: wrapInShellLayout(PlantVisionStrategy) },
  { path: '/ai/vision/inference', element: wrapInShellLayout(PlantVision) },
  { path: '/ai/vision/annotate/:datasetId', element: wrapProtected(VisionAnnotate) },

  // Redirects from legacy vision URLs
  { path: '/ai-vision', element: <Navigate to="/ai/vision" replace /> },
  { path: '/ai-vision/datasets', element: <Navigate to="/ai/vision/datasets" replace /> },
  { path: '/ai-vision/training', element: <Navigate to="/ai/vision/training" replace /> },
  { path: '/ai-vision/registry', element: <Navigate to="/ai/vision/registry" replace /> },
  { path: '/plant-vision', element: <Navigate to="/ai/vision" replace /> },
  { path: '/plant-vision/strategy', element: <Navigate to="/ai/vision/strategy" replace /> },
  { path: '/plant-vision/inference', element: <Navigate to="/ai/vision/inference" replace /> },
  { path: '/plant-vision/datasets', element: <Navigate to="/ai/vision/datasets" replace /> },
  { path: '/plant-vision/training', element: <Navigate to="/ai/vision/training" replace /> },
  { path: '/plant-vision/models', element: <Navigate to="/ai/vision/registry" replace /> },
  { path: '/plant-vision/annotate/:datasetId', element: <Navigate to="/ai/vision/annotate/:datasetId" replace /> },
  { path: '/vision', element: <Navigate to="/ai/vision" replace /> },
  { path: '/vision-dashboard', element: <Navigate to="/ai/vision" replace /> },

  // Other AI surfaces consolidated under /ai/*
  { path: '/ai/assistant', element: wrapProtected(ReevuChat, reevuFallback) },
  { path: '/ai/devguru', element: wrapProtected(DevGuru, <div className="min-h-screen flex items-center justify-center"><div className="animate-spin h-8 w-8 border-4 border-purple-500 border-t-transparent rounded-full" /></div>) },
  { path: '/ai/chrome', element: wrapInShellLayout(ChromeAI) },
  { path: '/ai/insights', element: wrapInShellLayout(InsightsDashboard) },
  { path: '/ai/apex-analytics', element: wrapInShellLayout(ApexAnalytics) },
  { path: '/ai/design-preview', element: wrapInShellLayout(DesignPreview) },
  { path: '/ai/settings', element: wrapSuperuser(AISettings) },
  { path: '/ai/diagnostics', element: wrapSuperuser(AIDiagnostics) },

  // Redirects from legacy AI URLs
  { path: '/ai-assistant', element: <Navigate to="/ai/assistant" replace /> },
  { path: '/chrome-ai', element: <Navigate to="/ai/chrome" replace /> },
  { path: '/insights', element: <Navigate to="/ai/insights" replace /> },
  { path: '/apex-analytics', element: <Navigate to="/ai/apex-analytics" replace /> },
  { path: '/design-preview', element: <Navigate to="/ai/design-preview" replace /> },
  { path: '/ai-settings', element: <Navigate to="/ai/settings" replace /> },
  { path: '/ai-diagnostics', element: <Navigate to="/ai/diagnostics" replace /> },
  { path: '/devguru', element: <Navigate to="/ai/devguru" replace /> },

];
