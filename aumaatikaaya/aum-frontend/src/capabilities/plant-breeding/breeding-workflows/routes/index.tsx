/**
 * Breeding routes — capability-owned.
 * Ownership: capabilities/breeding/routes
 */

import { lazy, Suspense } from 'react';
import type { RouteObject } from 'react-router-dom';
import { ProtectedRoute } from '@/platform/auth';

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

const Programs = lazy(() => import('../ui/pages/Programs').then((m) => ({ default: m.Programs })));
const ProgramForm = lazy(() => import('../ui/pages/ProgramForm').then((m) => ({ default: m.ProgramForm })));
const ProgramDetail = lazy(() => import('../ui/pages/ProgramDetail').then((m) => ({ default: m.ProgramDetail })));
const ProgramEdit = lazy(() => import('../ui/pages/ProgramEdit').then((m) => ({ default: m.ProgramEdit })));

const Trials = lazy(() => import('../ui/pages/Trials').then((m) => ({ default: m.Trials })));
const TrialForm = lazy(() => import('../ui/pages/TrialForm').then((m) => ({ default: m.TrialForm })));
const TrialEdit = lazy(() => import('../ui/pages/TrialEdit').then((m) => ({ default: m.TrialEdit })));
const TrialDetail = lazy(() => import('../ui/pages/TrialDetail').then((m) => ({ default: m.TrialDetail })));

const Studies = lazy(() => import('../ui/pages/Studies').then((m) => ({ default: m.Studies })));
const StudyForm = lazy(() => import('../ui/pages/StudyForm').then((m) => ({ default: m.StudyForm })));
const StudyDetail = lazy(() => import('../ui/pages/StudyDetail').then((m) => ({ default: m.StudyDetail })));

const Locations = lazy(() => import('../ui/pages/Locations').then((m) => ({ default: m.Locations })));
const LocationForm = lazy(() => import('../ui/pages/LocationForm').then((m) => ({ default: m.LocationForm })));
const LocationDetail = lazy(() => import('../ui/pages/LocationDetail').then((m) => ({ default: m.LocationDetail })));
const LocationEdit = lazy(() => import('../ui/pages/LocationEdit').then((m) => ({ default: m.LocationEdit })));

const Crosses = lazy(() => import('../ui/pages/Crosses').then((m) => ({ default: m.Crosses })));
const CrossForm = lazy(() => import('../ui/pages/CrossForm').then((m) => ({ default: m.CrossForm })));
const CrossLineage = lazy(() => import('../ui/pages/CrossLineage').then((m) => ({ default: m.CrossLineage })));
const CrossDetail = lazy(() => import('../ui/pages/CrossDetail').then((m) => ({ default: m.CrossDetail })));
const CrossingProjects = lazy(() => import('../ui/pages/CrossingProjects').then((m) => ({ default: m.CrossingProjects })));
const PlannedCrosses = lazy(() => import('../ui/pages/PlannedCrosses').then((m) => ({ default: m.PlannedCrosses })));
const CrossingPlanner = lazy(() => import('../ui/pages/CrossingPlanner').then((m) => ({ default: m.CrossingPlanner })));

const ResourceAllocation = lazy(() => import('../ui/pages/ResourceAllocation').then((m) => ({ default: m.ResourceAllocation })));
const PedigreeViewer = lazy(() => import('../ui/pages/PedigreeViewer').then((m) => ({ default: m.PedigreeViewer })));
const Progeny = lazy(() => import('../ui/pages/Progeny').then((m) => ({ default: m.Progeny })));
const Pedigree3D = lazy(() => import('../ui/pages/Pedigree3D').then((m) => ({ default: m.Pedigree3D })).catch(() => ({ default: () => <div className="p-8 text-center text-gray-500">3D Pedigree unavailable</div> })));
const BreedingHistory = lazy(() => import('../history/BreedingHistoryPage').then((m) => ({ default: m.BreedingHistoryPage })));
const CrossPrediction = lazy(() => import('../ui/pages/CrossPrediction').then((m) => ({ default: m.CrossPrediction })));
const PedigreeAnalysis = lazy(() => import('../ui/pages/PedigreeAnalysis').then((m) => ({ default: m.PedigreeAnalysis })));
const Selections = lazy(() => import('../ui/pages/Selections').then((m) => ({ default: m.Selections })));
const SelectionForm = lazy(() => import('../ui/pages/SelectionForm').then((m) => ({ default: m.SelectionForm })));
const SelectionDetail = lazy(() => import('../ui/pages/SelectionDetail').then((m) => ({ default: m.SelectionDetail })));
const SelectionIndex = lazy(() => import('../ui/pages/SelectionIndex').then((m) => ({ default: m.SelectionIndex })));
const SelectionIndexCalculator = lazy(() => import('../ui/pages/SelectionIndexCalculator').then((m) => ({ default: m.SelectionIndexCalculator })));
const PerformanceRanking = lazy(() => import('../ui/pages/PerformanceRanking').then((m) => ({ default: m.PerformanceRanking })));

export const breedingRoutes: RouteObject[] = [
  { path: '/programs', element: wrap(Programs) },
  { path: '/programs/new', element: wrap(ProgramForm) },
  { path: '/programs/:programDbId', element: wrap(ProgramDetail) },
  { path: '/programs/:programDbId/edit', element: wrap(ProgramEdit) },

  { path: '/trials', element: wrap(Trials) },
  { path: '/trials/new', element: wrap(TrialForm) },
  { path: '/trials/:trialDbId', element: wrap(TrialDetail) },
  { path: '/trials/:trialDbId/edit', element: wrap(TrialEdit) },

  { path: '/studies', element: wrap(Studies) },
  { path: '/studies/new', element: wrap(StudyForm) },
  { path: '/studies/:studyDbId', element: wrap(StudyDetail) },

  { path: '/locations', element: wrap(Locations) },
  { path: '/locations/new', element: wrap(LocationForm) },
  { path: '/locations/:locationDbId', element: wrap(LocationDetail) },
  { path: '/locations/:locationDbId/edit', element: wrap(LocationEdit) },

  { path: '/crosses', element: wrap(Crosses) },
  { path: '/crosses/new', element: wrap(CrossForm) },
  { path: '/crosses/lineage', element: wrap(CrossLineage) },
  { path: '/crosses/:id', element: wrap(CrossDetail) },
  // /crosses/:id/edit removed: the frozen breeding contract is append-only with no update semantics.
  { path: '/crossingprojects', element: wrap(CrossingProjects) },
  { path: '/plannedcrosses', element: wrap(PlannedCrosses) },
  { path: '/crossingplanner', element: wrap(CrossingPlanner) },

  { path: '/resource-allocation', element: wrap(ResourceAllocation) },
  { path: '/analysis/pedigree-viewer', element: wrap(PedigreeViewer) },
  { path: '/progeny', element: wrap(Progeny) },
  { path: '/pedigree', element: wrap(PedigreeViewer) },
  { path: '/pedigree-3d', element: wrap(Pedigree3D) },
  { path: '/breeding-history', element: wrap(BreedingHistory) },
  { path: '/cross-prediction', element: wrap(CrossPrediction) },
  { path: '/pedigree-analysis', element: wrap(PedigreeAnalysis) },
  { path: '/selections', element: wrap(Selections) },
  { path: '/selections/new', element: wrap(SelectionForm) },
  { path: '/selections/:id', element: wrap(SelectionDetail) },
  { path: '/selectionindex', element: wrap(SelectionIndex) },
  { path: '/selection-index-calculator', element: wrap(SelectionIndexCalculator) },
  { path: '/performance-ranking', element: wrap(PerformanceRanking) },
];
