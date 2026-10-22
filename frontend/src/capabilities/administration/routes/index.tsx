import { lazy, Suspense } from 'react';
import type { RouteObject } from 'react-router-dom';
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
const Search = lazy(() => import('../ui/pages/Search').then((m) => ({ default: m.Search })));
const People = lazy(() => import('../ui/pages/People').then((m) => ({ default: m.People })));
const PersonForm = lazy(() => import('../ui/pages/PersonForm').then((m) => ({ default: m.PersonForm })));
const PersonDetail = lazy(() => import('../ui/pages/PersonDetail').then((m) => ({ default: m.PersonDetail })));
const Seasons = lazy(() => import('../ui/pages/Seasons').then((m) => ({ default: m.Seasons })));
const StakeholderPortal = lazy(() => import('../ui/pages/StakeholderPortal').then((m) => ({ default: m.StakeholderPortal })));
const VarietyRelease = lazy(() => import('../ui/pages/VarietyRelease').then((m) => ({ default: m.VarietyRelease })));
const VarietyComparison = lazy(() => import('../ui/pages/VarietyComparison').then((m) => ({ default: m.VarietyComparison })));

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
];
