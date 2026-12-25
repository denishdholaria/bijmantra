/**
 * Phenotyping routes — capability-owned.
 */

import { lazy, Suspense } from 'react';
import type { RouteObject } from 'react-router-dom';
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

const Traits = lazy(() => import('../ui/pages/Traits').then((m) => ({ default: m.Traits })));
const TraitForm = lazy(() => import('../ui/pages/TraitForm').then((m) => ({ default: m.TraitForm })));
const TraitDetail = lazy(() => import('../ui/pages/TraitDetail').then((m) => ({ default: m.TraitDetail })));
const TraitEdit = lazy(() => import('../ui/pages/TraitEdit').then((m) => ({ default: m.TraitEdit })));
const Scales = lazy(() => import('../ui/pages/Scales').then((m) => ({ default: m.Scales })));
const Observations = lazy(() => import('../ui/pages/Observations').then((m) => ({ default: m.Observations })));
const DataCollect = lazy(() => import('../ui/pages/DataCollect').then((m) => ({ default: m.DataCollect })));
const ObservationUnits = lazy(() => import('../ui/pages/ObservationUnits').then((m) => ({ default: m.ObservationUnits })));
const ObservationUnitForm = lazy(() => import('../ui/pages/ObservationUnitForm').then((m) => ({ default: m.ObservationUnitForm })));
const Events = lazy(() => import('../ui/pages/Events').then((m) => ({ default: m.Events })));
const Images = lazy(() => import('../ui/pages/Images').then((m) => ({ default: m.Images })));
const DataQuality = lazy(() => import('../ui/pages/DataQuality').then((m) => ({ default: m.DataQuality })));
const Lists = lazy(() => import('../ui/pages/Lists').then((m) => ({ default: m.Lists })));
const ListDetail = lazy(() => import('../ui/pages/ListDetail').then((m) => ({ default: m.ListDetail })));
const Ontologies = lazy(() => import('../ui/pages/Ontologies').then((m) => ({ default: m.Ontologies })));
const TraitCalculator = lazy(() => import('../ui/pages/TraitCalculator').then((m) => ({ default: m.TraitCalculator })));
const VariableSetup = lazy(() => import('../ui/pages/VariableSetup').then((m) => ({ default: m.VariableSetup })));
const TraitDictionaryPreview = lazy(() => import('../ui/pages/TraitDictionaryPreview').then((m) => ({ default: m.TraitDictionaryPreview })));
const Variables = lazy(() => import('../ui/pages/Variables').then((m) => ({ default: m.Variables })));
const VariableDetail = lazy(() => import('../ui/pages/VariableDetail').then((m) => ({ default: m.VariableDetail })));
const PhenotypeComparison = lazy(() => import('../ui/pages/PhenotypeComparison').then((m) => ({ default: m.PhenotypeComparison })));
const PhenotypeAnalysis = lazy(() => import('../ui/pages/PhenotypeAnalysis').then((m) => ({ default: m.PhenotypeAnalysis })));
const PhenomicSelection = lazy(() => import('../ui/pages/PhenomicSelection').then((m) => ({ default: m.PhenomicSelection })));
const PhenomicUpload = lazy(() => import('../ui/pages/PhenomicUpload').then((m) => ({ default: m.PhenomicUpload })));

export const phenotypingRoutes: RouteObject[] = [
  { path: '/traits', element: wrap(Traits) },
  { path: '/traits/new', element: wrap(TraitForm) },
  { path: '/traits/:id', element: wrap(TraitDetail) },
  { path: '/traits/:id/edit', element: wrap(TraitEdit) },
  { path: '/scales', element: wrap(Scales) },
  { path: '/observations', element: wrap(Observations) },
  { path: '/observations/collect', element: wrap(DataCollect) },
  { path: '/observationunits', element: wrap(ObservationUnits) },
  { path: '/observationunits/new', element: wrap(ObservationUnitForm) },
  { path: '/events', element: wrap(Events) },
  { path: '/images', element: wrap(Images) },
  { path: '/dataquality', element: wrap(DataQuality) },
  { path: '/lists', element: wrap(Lists) },
  { path: '/lists/:id', element: wrap(ListDetail) },
  { path: '/ontologies', element: wrap(Ontologies) },
  { path: '/variables/setup', element: wrap(VariableSetup) },
  { path: '/variables/td-preview', element: wrap(TraitDictionaryPreview) },
  { path: '/variables', element: wrap(Variables) },
  { path: '/variables/:id', element: wrap(VariableDetail) },
  { path: '/calculator', element: wrap(TraitCalculator) },
  { path: '/comparison', element: wrap(PhenotypeComparison) },
  { path: '/phenotype-analysis', element: wrap(PhenotypeAnalysis) },
  { path: '/phenomic-selection', element: wrap(PhenomicSelection) },
  { path: '/phenomic-upload', element: wrap(PhenomicUpload) },
];
