import { lazy, Suspense, type ComponentType, type LazyExoticComponent } from 'react';
import { RouteObject, Navigate } from 'react-router-dom';
import { ProtectedRoute } from '@/components/ProtectedRoute';
import { CapabilityProtectedRoute } from '@/components/CapabilityProtectedRoute';
// import { Layout } from '@/components/Layout'; // Removed to avoid circular dependency

// Core Pages
// const Landing = lazy(() => import('@/pages/Landing'));
const Login = lazy(() => import('@/capabilities/administration/ui/pages/Login').then(m => ({ default: m.Login })));
const AuthCallback = lazy(() => import('@/platform/auth/features/AuthCallback').then(m => ({ default: m.AuthCallback })));
const Help = lazy(() => import('@/capabilities/administration/ui/pages/Help').then(m => ({ default: m.Help })));

// Lists & Resources
const CommonCropNames = lazy(() => import('@/capabilities/administration/ui/pages/CommonCropNames').then(m => ({ default: m.CommonCropNames })));

// Misc
const About = lazy(() => import('@/capabilities/administration/ui/pages/About').then(m => ({ default: m.About })));
const Vision = lazy(() => import('@/capabilities/ai/ui/pages/Vision').then(m => ({ default: m.Vision })));
const PretextDemo = lazy(() => import('@/capabilities/administration/ui/pages/PretextDemo').then(m => ({ default: m.PretextDemo })));
const VisionDashboard = lazy(() => import('@/capabilities/ai/ui/pages/VisionDashboard').then(m => ({ default: m.VisionDashboard })));
const VisionDatasets = lazy(() => import('@/capabilities/ai/ui/pages/VisionDatasets').then(m => ({ default: m.VisionDatasets })));
const VisionAnnotate = lazy(() => import('@/capabilities/ai/ui/pages/VisionAnnotate').then(m => ({ default: m.VisionAnnotate })));
const VisionTraining = lazy(() => import('@/capabilities/ai/ui/pages/VisionTraining').then(m => ({ default: m.VisionTraining })));
const VisionRegistry = lazy(() => import('@/capabilities/ai/ui/pages/VisionRegistry').then(m => ({ default: m.VisionRegistry })));
const PlantVision = lazy(() => import('@/capabilities/ai/ui/pages/PlantVision').then(m => ({ default: m.PlantVision })));
const Inspiration = lazy(() => import('@/capabilities/administration/ui/pages/Inspiration').then(m => ({ default: m.Inspiration })));
const HelpCenter = lazy(() => import('@/capabilities/administration/ui/pages/HelpCenter').then(m => ({ default: m.HelpCenter })));
const QuickGuide = lazy(() => import('@/capabilities/administration/ui/pages/QuickGuide').then(m => ({ default: m.QuickGuide })));
const FAQ = lazy(() => import('@/capabilities/administration/ui/pages/FAQ').then(m => ({ default: m.FAQ })));
const KeyboardShortcuts = lazy(() => import('@/capabilities/administration/ui/pages/KeyboardShortcuts').then(m => ({ default: m.KeyboardShortcuts })));
const Feedback = lazy(() => import('@/capabilities/administration/ui/pages/Feedback').then(m => ({ default: m.Feedback })));
const Tips = lazy(() => import('@/capabilities/administration/ui/pages/Tips').then(m => ({ default: m.Tips })));
const Contact = lazy(() => import('@/capabilities/administration/ui/pages/Contact').then(m => ({ default: m.Contact })));
const Privacy = lazy(() => import('@/capabilities/administration/ui/pages/Privacy').then(m => ({ default: m.Privacy })));
const Terms = lazy(() => import('@/capabilities/administration/ui/pages/Terms').then(m => ({ default: m.Terms })));

// Field & Operations (Misc)
const Statistics = lazy(() => import('@/capabilities/administration/ui/pages/Statistics').then(m => ({ default: m.Statistics })));
const PublicationTracker = lazy(() => import('@/capabilities/administration/ui/pages/PublicationTracker').then(m => ({ default: m.PublicationTracker })));
const TrainingHub = lazy(() => import('@/capabilities/administration/ui/pages/TrainingHub').then(m => ({ default: m.TrainingHub })));
const BreedingGoals = lazy(() => import('@/capabilities/administration/ui/pages/BreedingGoals').then(m => ({ default: m.BreedingGoals })));
const GrowthTracker = lazy(() => import('@/capabilities/administration/ui/pages/GrowthTracker').then(m => ({ default: m.GrowthTracker })));
const BlockchainTraceability = lazy(() => import('@/capabilities/administration/ui/pages/BlockchainTraceability').then(m => ({ default: m.BlockchainTraceability })));
const AnalyticsDashboard = lazy(() => import('@/capabilities/administration/ui/pages/AnalyticsDashboard').then(m => ({ default: m.AnalyticsDashboard })));
const NotificationCenter = lazy(() => import('@/capabilities/administration/ui/pages/NotificationCenter').then(m => ({ default: m.NotificationCenter })));
const ParentSelection = lazy(() => import('@/capabilities/administration/ui/pages/ParentSelection').then(m => ({ default: m.ParentSelection })));
const ActivityTimeline = lazy(() => import('@/capabilities/administration/ui/pages/ActivityTimeline').then(m => ({ default: m.ActivityTimeline })));
const QuickEntry = lazy(() => import('@/capabilities/administration/ui/pages/QuickEntry').then(m => ({ default: m.QuickEntry })));
const SelectionDecision = lazy(() => import('@/capabilities/administration/ui/pages/SelectionDecision').then(m => ({ default: m.SelectionDecision })));
const SeasonPlanning = lazy(() => import('@/capabilities/administration/ui/pages/SeasonPlanning').then(m => ({ default: m.SeasonPlanning })));

// Helper
const Layout = lazy(() => import('@/components/Layout').then(m => ({ default: m.Layout })));

const wrap = (Component: LazyExoticComponent<ComponentType> | ComponentType) => (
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
  Component: LazyExoticComponent<ComponentType> | ComponentType,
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

function GatewayShellHome() {
  return null;
}

export const coreRoutes: RouteObject[] = [
  // Public
  { path: '/', element: <ProtectedRoute><Navigate to="/gateway" replace /></ProtectedRoute> },
  { path: '/login', element: <Login /> },
  { path: '/auth/callback', element: <AuthCallback /> },
  { path: '/gateway', element: <ProtectedRoute><GatewayShellHome /></ProtectedRoute> },
  
  // Dashboard & Profile
  
  { path: '/notifications', element: <Navigate to="/notification-center" replace /> },

  // Lists & Entities
  { path: '/crops', element: wrap(CommonCropNames) },

  // Vision Module
  { path: '/ai-vision', element: wrap(VisionDashboard) },
  { path: '/vision-dashboard', element: <Navigate to="/ai-vision" replace /> },
  { path: '/vision/datasets', element: wrap(VisionDatasets) },
  { path: '/vision/annotate/:datasetId', element: wrap(VisionAnnotate) },
  { path: '/vision/training', element: wrap(VisionTraining) },
  { path: '/vision/registry', element: wrap(VisionRegistry) },
  { path: '/plant-vision', element: wrap(PlantVision) },

  // Info & Docs
  { path: '/about', element: wrap(About) },
  { path: '/vision', element: wrap(Vision) },
  { path: '/inspiration', element: wrap(Inspiration) },
  { path: '/help', element: wrap(HelpCenter) },
  { path: '/help/docs', element: wrap(Help) },
  { path: '/quick-guide', element: wrap(QuickGuide) },
  { path: '/faq', element: wrap(FAQ) },
  { path: '/keyboard-shortcuts', element: wrap(KeyboardShortcuts) },
  { path: '/feedback', element: wrap(Feedback) },
  { path: '/tips', element: wrap(Tips) },
  { path: '/knowledge/training', element: wrap(TrainingHub) },
  { path: '/contact', element: wrap(Contact) },
  { path: '/privacy', element: wrap(Privacy) },
  { path: '/terms', element: wrap(Terms) },
  { path: '/pretext-demo', element: wrap(PretextDemo) },

  // Misc Operations (Legacy/Other)
  { path: '/statistics', element: wrap(Statistics) },
  { path: '/publications', element: wrap(PublicationTracker) },
  { path: '/training', element: wrap(TrainingHub) },
  { path: '/breeding-goals', element: wrap(BreedingGoals) },
  { path: '/growth-tracker', element: wrap(GrowthTracker) },
  { path: '/blockchain', element: wrap(BlockchainTraceability) },
  { path: '/analytics', element: wrap(AnalyticsDashboard) },
  { path: '/notification-center', element: wrap(NotificationCenter) },
  { path: '/parent-selection', element: wrap(ParentSelection) },
  { path: '/activity', element: wrap(ActivityTimeline) },
  { path: '/quick-entry', element: wrap(QuickEntry) },
  { path: '/selection-decision', element: wrap(SelectionDecision) },
  { path: '/season-planning', element: wrap(SeasonPlanning) },
];
