import { lazy } from 'react';
import { RouteObject } from 'react-router-dom';
import { cropIntelligenceRoutes } from '@/capabilities/field-research/crop-intelligence';
import { cropProtectionRoutes } from '@/capabilities/field-research/crop-protection';
import { soilNutrientsRoutes } from '@/capabilities/field-research/soil-nutrients';
import { waterIrrigationRoutes } from '@/capabilities/field-research/water-irrigation';
import { wrapWithAppShell } from './routeShell';

const CropIntelligenceDivision = lazy(() => import('@/capabilities/field-research/crop-intelligence'));
const CropProtectionDivision = lazy(() => import('@/capabilities/field-research/crop-protection'));
const SoilNutrientsDivision = lazy(() => import('@/capabilities/field-research/soil-nutrients'));
const WaterIrrigationDivision = lazy(() => import('@/capabilities/field-research/water-irrigation'));

const SoilNutrientsCarbonTracker = lazy(() => import('@/capabilities/field-research/soil-nutrients/pages/CarbonTracker').then(m => ({ default: m.CarbonTracker })));
const SoilAnalysis = lazy(() => import('@/capabilities/field-research/soil/ui/pages/SoilAnalysis').then(m => ({ default: m.SoilAnalysis })));
const CropCalendar = lazy(() => import('@/capabilities/field-research/field/ui/pages/CropCalendar').then(m => ({ default: m.CropCalendar })));

export const cropSystemsRoutes: RouteObject[] = [
  { path: '/soil-nutrients', element: wrapWithAppShell(SoilNutrientsDivision), children: soilNutrientsRoutes },
  { path: '/crop-intelligence', element: wrapWithAppShell(CropIntelligenceDivision), children: cropIntelligenceRoutes },
  { path: '/crop-protection', element: wrapWithAppShell(CropProtectionDivision), children: cropProtectionRoutes },
  { path: '/water-irrigation', element: wrapWithAppShell(WaterIrrigationDivision), children: waterIrrigationRoutes },
  { path: '/soil', element: wrapWithAppShell(SoilAnalysis) },
  { path: '/sustainability', element: wrapWithAppShell(SoilNutrientsCarbonTracker) },
];