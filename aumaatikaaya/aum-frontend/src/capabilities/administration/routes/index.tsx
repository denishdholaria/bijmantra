import { lazy, Suspense } from 'react';
import type { RouteObject } from 'react-router-dom';
import { Navigate } from 'react-router-dom';
import { ProtectedRoute } from '@/components/ProtectedRoute';

const Layout = lazy(() => import('@/components/Layout').then((m) => ({ default: m.Layout })));

function wrap(C: React.LazyExoticComponent<React.ComponentType> | React.ComponentType) {
  const Comp = C as React.ComponentType;
  return (
    <ProtectedRoute>
      <Suspense fallback={null}>
        <Layout>
          <Suspense fallback={<div className="p-8 text-center">Loading...</div>}>
            <Comp />
          </Suspense>
        </Layout>
      </Suspense>
    </ProtectedRoute>
  );
}

const AdminDashboard = lazy(() => import('../ui/pages/AdminDashboard'));
const UserManagement = lazy(() => import('../ui/pages/UserManagement').then((m) => ({ default: m.UserManagement })));
const SystemSettings = lazy(() => import('../ui/pages/SystemSettings').then((m) => ({ default: m.SystemSettings })));
const SystemHealth = lazy(() => import('../ui/pages/SystemHealth').then((m) => ({ default: m.SystemHealth })));
const SecurityDashboard = lazy(() => import('../ui/pages/SecurityDashboard').then((m) => ({ default: m.SecurityDashboard })));
const BackupRestore = lazy(() => import('../ui/pages/BackupRestore').then((m) => ({ default: m.BackupRestore })));
const ServerInfo = lazy(() => import('../ui/pages/ServerInfo').then((m) => ({ default: m.ServerInfo })));
const AuditLog = lazy(() => import('../ui/pages/AuditLog').then((m) => ({ default: m.AuditLog })));
const ImportExport = lazy(() => import('../ui/pages/ImportExport').then((m) => ({ default: m.ImportExport })));
const DataValidation = lazy(() => import('../ui/pages/DataValidation').then((m) => ({ default: m.DataValidation })));
const DataSync = lazy(() => import('../ui/components/DataSync').then((m) => ({ default: m.DataSyncStatus })));
const DataExportTemplates = lazy(() => import('../ui/pages/DataExportTemplates').then((m) => ({ default: m.DataExportTemplates })));
const APIExplorer = lazy(() => import('../ui/pages/APIExplorer').then((m) => ({ default: m.APIExplorer })));
const BatchOperations = lazy(() => import('../ui/pages/BatchOperations').then((m) => ({ default: m.BatchOperations })));
const WorkflowAutomation = lazy(() => import('../ui/pages/WorkflowAutomation').then((m) => ({ default: m.WorkflowAutomation })));
const LanguageSettings = lazy(() => import('../ui/pages/LanguageSettings').then((m) => ({ default: m.LanguageSettings })));
const MobileApp = lazy(() => import('../ui/pages/MobileApp').then((m) => ({ default: m.MobileApp })));
const OfflineMode = lazy(() => import('../ui/pages/OfflineMode').then((m) => ({ default: m.OfflineMode })));
const TeamManagement = lazy(() => import('../ui/pages/TeamManagement').then((m) => ({ default: m.TeamManagement })));
const ComplianceTracker = lazy(() => import('../ui/pages/ComplianceTracker').then((m) => ({ default: m.ComplianceTracker })));
const CostAnalysis = lazy(() => import('../ui/pages/CostAnalysis').then((m) => ({ default: m.CostAnalysis })));
const ProtocolLibrary = lazy(() => import('../ui/pages/ProtocolLibrary').then((m) => ({ default: m.ProtocolLibrary })));
const ResourceCalendar = lazy(() => import('../ui/pages/ResourceCalendar').then((m) => ({ default: m.ResourceCalendar })));
const Settings = lazy(() => import('../ui/pages/Settings').then((m) => ({ default: m.Settings })));
const Profile = lazy(() => import('../ui/pages/Profile').then((m) => ({ default: m.Profile })));
const IntegrationsHub = lazy(() => import('../integrations/pages/Dashboard').then((m) => ({ default: m.Dashboard })));
const OuterRimsInitiative = lazy(() => import('../ui/pages/OuterRimsInitiative').then((m) => ({ default: m.OuterRimsInitiative })));
const Search = lazy(() => import('../ui/pages/Search').then((m) => ({ default: m.Search })));
const People = lazy(() => import('../ui/pages/People').then((m) => ({ default: m.People })));
const PersonForm = lazy(() => import('../ui/pages/PersonForm').then((m) => ({ default: m.PersonForm })));
const PersonDetail = lazy(() => import('../ui/pages/PersonDetail').then((m) => ({ default: m.PersonDetail })));
const Seasons = lazy(() => import('../ui/pages/Seasons').then((m) => ({ default: m.Seasons })));
const StakeholderPortal = lazy(() => import('../ui/pages/StakeholderPortal').then((m) => ({ default: m.StakeholderPortal })));
const VarietyRelease = lazy(() => import('../ui/pages/VarietyRelease').then((m) => ({ default: m.VarietyRelease })));
const VarietyComparison = lazy(() => import('../ui/pages/VarietyComparison').then((m) => ({ default: m.VarietyComparison })));

const GatewayShellHome = () => null;

const Login = lazy(() => import('@/capabilities/administration/ui/pages/Login').then(m => ({ default: m.Login })));
const AuthCallback = lazy(() => import('@/platform/auth/features/AuthCallback').then(m => ({ default: m.AuthCallback })));
const Help = lazy(() => import('@/capabilities/administration/ui/pages/Help').then(m => ({ default: m.Help })));
const CommonCropNames = lazy(() => import('@/capabilities/administration/ui/pages/CommonCropNames').then(m => ({ default: m.CommonCropNames })));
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

export const administrationRoutes: RouteObject[] = [
  { path: '/admin/dashboard', element: wrap(AdminDashboard) },
  { path: '/users', element: wrap(UserManagement) },
  { path: '/system-settings', element: wrap(SystemSettings) },
  { path: '/system-health', element: wrap(SystemHealth) },
  { path: '/security', element: wrap(SecurityDashboard) },
  { path: '/backup', element: wrap(BackupRestore) },
  { path: '/serverinfo', element: wrap(ServerInfo) },
  { path: '/auditlog', element: wrap(AuditLog) },
  { path: '/import-export', element: wrap(ImportExport) },
  { path: '/data-validation', element: wrap(DataValidation) },
  { path: '/data-sync', element: wrap(DataSync) },
  { path: '/export-templates', element: wrap(DataExportTemplates) },
  { path: '/api-explorer', element: wrap(APIExplorer) },
  { path: '/batch-operations', element: wrap(BatchOperations) },
  { path: '/workflows', element: wrap(WorkflowAutomation) },
  { path: '/languages', element: wrap(LanguageSettings) },
  { path: '/mobile-app', element: wrap(MobileApp) },
  { path: '/offline', element: wrap(OfflineMode) },
  { path: '/team-management', element: wrap(TeamManagement) },
  { path: '/compliance', element: wrap(ComplianceTracker) },
  { path: '/cost-analysis', element: wrap(CostAnalysis) },
  { path: '/protocols', element: wrap(ProtocolLibrary) },
  { path: '/resource-calendar', element: wrap(ResourceCalendar) },
  { path: '/settings', element: wrap(Settings) },
  { path: '/profile', element: wrap(Profile) },
  { path: '/search', element: wrap(Search) },
  { path: '/people', element: wrap(People) },
  { path: '/people/new', element: wrap(PersonForm) },
  { path: '/people/:id', element: wrap(PersonDetail) },
  { path: '/people/:id/edit', element: wrap(PersonForm) },
  { path: '/seasons', element: wrap(Seasons) },
  { path: '/stakeholders', element: wrap(StakeholderPortal) },
  { path: '/variety-release', element: wrap(VarietyRelease) },
  { path: '/varietycomparison', element: wrap(VarietyComparison) },
  { path: '/variety-comparison', element: wrap(VarietyComparison) },
  { path: '/', element: <ProtectedRoute><Navigate to="/gateway" replace /></ProtectedRoute> },
  { path: '/login', element: <Login /> },
  { path: '/auth/callback', element: <AuthCallback /> },
  { path: '/gateway', element: <ProtectedRoute><GatewayShellHome /></ProtectedRoute> },
  { path: '/notifications', element: <Navigate to="/notification-center" replace /> },
  { path: '/crops', element: wrap(CommonCropNames) },
  { path: '/about', element: wrap(About) },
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
  { path: '/integrations', element: wrap(IntegrationsHub) },
  { path: '/outer-rims', element: wrap(OuterRimsInitiative) },
];
