/**
 * Genomics routes.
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

const GenomicSelection = lazy(() => import('../ui/pages/GenomicSelection').then((m) => ({ default: m.GenomicSelection })));
const QTLMapping = lazy(() => import('../ui/pages/QTLMapping').then((m) => ({ default: m.QTLMapping })));
const GxEInteraction = lazy(() => import('../ui/pages/GxEInteraction').then((m) => ({ default: m.GxEInteraction })));
const HaplotypeAnalysis = lazy(() => import('../ui/pages/HaplotypeAnalysis').then((m) => ({ default: m.HaplotypeAnalysis })));
const LinkageDisequilibrium = lazy(() => import('../ui/pages/LinkageDisequilibrium').then((m) => ({ default: m.LinkageDisequilibrium })));
const PopulationGenetics = lazy(() => import('../ui/pages/PopulationGenetics').then((m) => ({ default: m.PopulationGenetics })));
const MarkerAssistedSelection = lazy(() => import('../ui/pages/MarkerAssistedSelection').then((m) => ({ default: m.MarkerAssistedSelection })));
const GeneticDiversity = lazy(() => import('../ui/pages/GeneticDiversity').then((m) => ({ default: m.GeneticDiversity })));
const Variants = lazy(() => import('../ui/pages/Variants').then((m) => ({ default: m.Variants })));
const VariantDetail = lazy(() => import('../ui/pages/VariantDetail').then((m) => ({ default: m.VariantDetail })));
const VariantSets = lazy(() => import('../ui/pages/VariantSets').then((m) => ({ default: m.VariantSets })));
const CallSets = lazy(() => import('../ui/pages/CallSets').then((m) => ({ default: m.CallSets })));
const AlleleMatrix = lazy(() => import('../ui/pages/AlleleMatrix').then((m) => ({ default: m.AlleleMatrix })));
const GenomeMaps = lazy(() => import('../ui/pages/GenomeMaps').then((m) => ({ default: m.GenomeMaps })));
const GeneticMap = lazy(() => import('../ui/pages/GeneticMap').then((m) => ({ default: m.GeneticMap })));
const Markers = lazy(() => import('../ui/pages/Markers').then((m) => ({ default: m.Markers })));
const MarkerPositions = lazy(() => import('../ui/pages/MarkerPositions').then((m) => ({ default: m.MarkerPositions })));
const GeneticCorrelation = lazy(() => import('../ui/pages/GeneticCorrelation').then((m) => ({ default: m.GeneticCorrelation })));
const WasmGenomics = lazy(() => import('../ui/pages/WasmGenomics').then((m) => ({ default: m.WasmGenomics })));
const GeneticGain = lazy(() => import('../ui/pages/GeneticGain').then((m) => ({ default: m.GeneticGain })));
const GeneticGainTracker = lazy(() => import('../ui/pages/GeneticGainTracker').then((m) => ({ default: m.GeneticGainTracker })));
const GeneticGainCalculator = lazy(() => import('../ui/pages/GeneticGainCalculator').then((m) => ({ default: m.GeneticGainCalculator })));
const Bioinformatics = lazy(() => import('../ui/pages/Bioinformatics').then((m) => ({ default: m.Bioinformatics })));
const MolecularBreeding = lazy(() => import('../ui/pages/MolecularBreeding').then((m) => ({ default: m.MolecularBreeding })));
const ParentageAnalysis = lazy(() => import('../ui/pages/ParentageAnalysis').then((m) => ({ default: m.ParentageAnalysis })));
const StructureDashboard = lazy(() => import('../ui/pages/StructureDashboard').then((m) => ({ default: m.default })));
const MixedModelTool = lazy(() => import('../ui/pages/MixedModelTool').then((m) => ({ default: m.default })));
const WasmGBLUP = lazy(() => import('../ui/pages/WasmGBLUP').then((m) => ({ default: m.WasmGBLUP })));
const GblupAnalysis = lazy(() => import('../ui/pages/GblupAnalysis').then((m) => ({ default: m.GblupAnalysis })));
const GblupCvAnalysis = lazy(() => import('../ui/pages/GblupCvAnalysis').then((m) => ({ default: m.GblupCvAnalysis })));
const GblupLfoAnalysis = lazy(() => import('../ui/pages/GblupLfoAnalysis').then((m) => ({ default: m.GblupLfoAnalysis })));
const GblupForwardTimeAnalysis = lazy(() => import('../ui/pages/GblupForwardTimeAnalysis').then((m) => ({ default: m.GblupForwardTimeAnalysis })));
const GblupMultiEnvAnalysis = lazy(() => import('../ui/pages/GblupMultiEnvAnalysis').then((m) => ({ default: m.GblupMultiEnvAnalysis })));
const WasmPopGen = lazy(() => import('../ui/pages/WasmPopGen').then((m) => ({ default: m.WasmPopGen })));
const WasmLDAnalysis = lazy(() => import('../ui/pages/WasmLDAnalysis').then((m) => ({ default: m.WasmLDAnalysis })));
const WasmSelectionIndex = lazy(() => import('../ui/pages/WasmSelectionIndex').then((m) => ({ default: m.WasmSelectionIndex })));

export const genomicsRoutes: RouteObject[] = [
  { path: '/genomic-selection', element: wrap(GenomicSelection) },
  { path: '/qtl-mapping', element: wrap(QTLMapping) },
  { path: '/gxe-interaction', element: wrap(GxEInteraction) },
  { path: '/haplotype-analysis', element: wrap(HaplotypeAnalysis) },
  { path: '/linkage-disequilibrium', element: wrap(LinkageDisequilibrium) },
  { path: '/population-genetics', element: wrap(PopulationGenetics) },
  { path: '/marker-assisted-selection', element: wrap(MarkerAssistedSelection) },
  { path: '/genetic-diversity', element: wrap(GeneticDiversity) },
  { path: '/variants', element: wrap(Variants) },
  { path: '/variants/:id', element: wrap(VariantDetail) },
  { path: '/variantsets', element: wrap(VariantSets) },
  { path: '/callsets', element: wrap(CallSets) },
  { path: '/allelematrix', element: wrap(AlleleMatrix) },
  { path: '/genomemaps', element: wrap(GenomeMaps) },
  { path: '/genetic-map', element: wrap(GeneticMap) },
  { path: '/markers', element: wrap(Markers) },
  { path: '/markerpositions', element: wrap(MarkerPositions) },
  { path: '/genetic-correlation', element: wrap(GeneticCorrelation) },
  { path: '/wasm-genomics', element: wrap(WasmGenomics) },
  { path: '/geneticgain', element: wrap(GeneticGain) },
  { path: '/genetic-gain-calculator', element: wrap(GeneticGainCalculator) },
  { path: '/genetic-gain-tracker', element: wrap(GeneticGainTracker) },
  { path: '/bioinformatics', element: wrap(Bioinformatics) },
  { path: '/molecular-breeding', element: wrap(MolecularBreeding) },
  { path: '/parentage-analysis', element: wrap(ParentageAnalysis) },
  { path: '/analysis/structure', element: wrap(StructureDashboard) },
  { path: '/analysis/mixed-model', element: wrap(MixedModelTool) },
  { path: '/wasm-gblup', element: wrap(WasmGBLUP) },
  { path: '/gblup-analysis', element: wrap(GblupAnalysis) },
  { path: '/gblup-cv-analysis', element: wrap(GblupCvAnalysis) },
  { path: '/gblup-lfo-analysis', element: wrap(GblupLfoAnalysis) },
{ path: '/gblup-forward-time-analysis', element: wrap(GblupForwardTimeAnalysis) },
{ path: '/gblup-multi-environment-analysis', element: wrap(GblupMultiEnvAnalysis) },
  { path: '/wasm-popgen', element: wrap(WasmPopGen) },
  { path: '/wasm-ld', element: wrap(WasmLDAnalysis) },
  { path: '/wasm-selection', element: wrap(WasmSelectionIndex) },
];
