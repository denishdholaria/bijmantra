import { lazy } from 'react';
import { RouteObject } from 'react-router-dom';
import { wrapWithAppShell } from './routeShell';

// Integration Hub
const IntegrationsHub = lazy(() => import('@/capabilities/administration/integrations/pages/Dashboard'));

// Sun-Earth Systems Division
const SunEarthDashboard = lazy(() => import('@/capabilities/field-research/sun-earth-systems/pages/Dashboard'));
const SunEarthSolarActivity = lazy(() => import('@/capabilities/field-research/sun-earth-systems/pages/SolarActivity'));
const SunEarthPhotoperiod = lazy(() => import('@/capabilities/field-research/sun-earth-systems/pages/Photoperiod'));
const SunEarthUVIndex = lazy(() => import('@/capabilities/field-research/sun-earth-systems/pages/UVIndex'));

// Space Research Division (removed sensor-networks imports - migrated to capability pack via D5-sensor)

const SoilAnalysis = lazy(() => import('@/capabilities/field-research/soil/ui/pages/SoilAnalysis').then(m => ({ default: m.SoilAnalysis })));
const FertilizerCalculator = lazy(() => import('@/capabilities/field-research/crop-intelligence/pages/FertilizerCalculator').then(m => ({ default: m.FertilizerCalculator })));

const CropIntelligenceGDDTracker = lazy(() => import('@/capabilities/field-research/crop-intelligence/pages/GDDTracker').then(m => ({ default: m.GDDTracker })));

const AbioticStress = lazy(() => import('@/capabilities/field-research/crop-protection/pages/AbioticStress').then(m => ({ default: m.AbioticStress })));


// Plant Sciences Hub
const PlantSciencesHub = lazy(() => import('@/capabilities/plant-breeding/ui/pages/PlantSciencesHub').then(m => ({ default: m.PlantSciencesHub })));

// Outer Rims Initiative
const OuterRimsInitiative = lazy(() => import('@/capabilities/administration/ui/pages/OuterRimsInitiative').then(m => ({ default: m.OuterRimsInitiative })));

export const futureRoutes: RouteObject[] = [
  // Integrations
  { path: '/integrations', element: wrapWithAppShell(IntegrationsHub) },

  // Earth Systems compatibility aliases
  { path: '/earth-systems', element: wrapWithAppShell(SoilAnalysis) },
  { path: '/earth-systems/gdd', element: wrapWithAppShell(CropIntelligenceGDDTracker) },
  { path: '/earth-systems/drought', element: wrapWithAppShell(AbioticStress) },
  { path: '/earth-systems/soil', element: wrapWithAppShell(SoilAnalysis) },
  { path: '/earth-systems/inputs', element: wrapWithAppShell(FertilizerCalculator) },

  // Sun-Earth
  { path: '/sun-earth-systems', element: wrapWithAppShell(SunEarthDashboard) },
  { path: '/sun-earth-systems/dashboard', element: wrapWithAppShell(SunEarthDashboard) },
  { path: '/sun-earth-systems/solar-activity', element: wrapWithAppShell(SunEarthSolarActivity) },
  { path: '/sun-earth-systems/photoperiod', element: wrapWithAppShell(SunEarthPhotoperiod) },
  { path: '/sun-earth-systems/uv-index', element: wrapWithAppShell(SunEarthUVIndex) },

  // Space Research (D5-sensor: /sensor-networks/* routes migrated to capability pack)

  // Plant Sciences Hub
  { path: '/plant-sciences', element: wrapWithAppShell(PlantSciencesHub) },

  // Outer Rims Initiative
  { path: '/outer-rims', element: wrapWithAppShell(OuterRimsInitiative) },
];
