/**
 * Field routes.
 */
import { lazy, Suspense } from 'react';
import type { RouteObject } from 'react-router-dom';
import { FieldDashboard } from '../ui/pages/FieldDashboard';
import { FieldScan } from '../ui/pages/FieldScan';
import { FieldSync } from '../ui/pages/FieldSync';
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

const FieldBook = lazy(() => import('../ui/pages/FieldBook').then((m) => ({ default: m.FieldBook })));
const FieldMap = lazy(() => import('../ui/pages/FieldMap').then((m) => ({ default: m.FieldMap })));
const FieldLayout = lazy(() => import('../ui/pages/FieldLayout').then((m) => ({ default: m.FieldLayout })));
const HarvestLog = lazy(() => import('../ui/pages/HarvestLog').then((m) => ({ default: m.HarvestLog })));
const YieldMap = lazy(() => import('../ui/pages/YieldMap').then((m) => ({ default: m.YieldMap })));
const Weather = lazy(() => import('../ui/pages/Weather').then((m) => ({ default: m.Weather })));
const WeatherForecast = lazy(() => import('../ui/pages/WeatherForecast').then((m) => ({ default: m.WeatherForecast })));
const WeatherStationManagement = lazy(() => import('../ui/pages/WeatherStationManagement').then((m) => ({ default: m.WeatherStationManagement })));
const IrrigationPlanner = lazy(() => import('../ui/pages/IrrigationPlanner').then((m) => ({ default: m.IrrigationPlanner })));
const CropCalendar = lazy(() => import('../ui/pages/CropCalendar').then((m) => ({ default: m.CropCalendar })));
const HarvestPlanner = lazy(() => import('../ui/pages/HarvestPlanner').then((m) => ({ default: m.HarvestPlanner })));
const NurseryManagement = lazy(() => import('../ui/pages/NurseryManagement').then((m) => ({ default: m.NurseryManagement })));
const PhenologyTracker = lazy(() => import('../ui/pages/PhenologyTracker').then((m) => ({ default: m.PhenologyTracker })));
const FieldScanner = lazy(() => import('../ui/pages/FieldScanner').then((m) => ({ default: m.FieldScanner })));
const EnvironmentMonitor = lazy(() => import('../ui/pages/EnvironmentMonitor').then((m) => ({ default: m.EnvironmentMonitor })));
const PlotHistory = lazy(() => import('../ui/pages/PlotHistory').then((m) => ({ default: m.PlotHistory })));
const DroneIntegration = lazy(() => import('../ui/pages/DroneIntegration').then((m) => ({ default: m.DroneIntegration })));
const IoTSensors = lazy(() => import('../ui/pages/IoTSensors').then((m) => ({ default: m.IoTSensors })));
const FieldPlanning = lazy(() => import('../ui/pages/FieldPlanning').then((m) => ({ default: m.FieldPlanning })));
const HarvestManagement = lazy(() => import('../ui/pages/HarvestManagement').then((m) => ({ default: m.HarvestManagement })));
const SpatialAnalysis = lazy(() => import('../ui/pages/SpatialAnalysis').then((m) => ({ default: m.SpatialAnalysis })));
const LabelPrinting = lazy(() => import('../ui/pages/LabelPrinting').then((m) => ({ default: m.LabelPrinting })));

export const fieldRoutes: RouteObject[] = [
  { path: '/fieldbook', element: wrap(FieldBook) },
  { path: '/field-map', element: wrap(FieldMap) },
  { path: '/fieldlayout', element: wrap(FieldLayout) },
  { path: '/harvest-log', element: wrap(HarvestLog) },
  { path: '/yieldmap', element: wrap(YieldMap) },
  { path: '/earth-systems/weather', element: wrap(Weather) },
  { path: '/earth-systems/climate', element: wrap(WeatherForecast) },
  { path: '/earth-systems/irrigation', element: wrap(IrrigationPlanner) },
  { path: '/earth-systems/map', element: wrap(Weather) },
  { path: '/weather', element: wrap(Weather) },
  { path: '/weather-forecast', element: wrap(WeatherForecast) },
  { path: '/weather/stations', element: wrap(WeatherStationManagement) },
  { path: '/crop-calendar', element: wrap(CropCalendar) },
  { path: '/irrigation', element: wrap(IrrigationPlanner) },
  { path: '/harvest', element: wrap(HarvestPlanner) },
  { path: '/nursery', element: wrap(NurseryManagement) },
  { path: '/phenology', element: wrap(PhenologyTracker) },
  { path: '/field-scanner', element: wrap(FieldScanner) },
  { path: '/environment-monitor', element: wrap(EnvironmentMonitor) },
  { path: '/plot-history', element: wrap(PlotHistory) },
  { path: '/drones', element: wrap(DroneIntegration) },
  { path: '/iot-sensors', element: wrap(IoTSensors) },
  { path: '/field-planning', element: wrap(FieldPlanning) },
  { path: '/harvest-management', element: wrap(HarvestManagement) },
  { path: '/spatial-analysis', element: wrap(SpatialAnalysis) },
  { path: '/labels', element: wrap(LabelPrinting) },
  { path: '/field/dashboard', element: <FieldDashboard /> },
  { path: '/field/scan', element: <FieldScan /> },
  { path: '/field/sync', element: <FieldSync /> },
];
