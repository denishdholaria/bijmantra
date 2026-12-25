import { lazy } from 'react';
import { RouteObject } from 'react-router-dom';

const Dashboard = lazy(() => import('./pages/Dashboard').then(m => ({ default: m.Dashboard })));
const IrrigationSchedules = lazy(() => import('./pages/IrrigationSchedules').then(m => ({ default: m.IrrigationSchedules })));
const WaterBalance = lazy(() => import('./pages/WaterBalance').then(m => ({ default: m.WaterBalance })));
const SoilMoisture = lazy(() => import('./pages/SoilMoisture').then(m => ({ default: m.SoilMoisture })));

export const waterIrrigationRoutes: RouteObject[] = [
  { path: '/water-irrigation', element: <Dashboard /> },
  { path: '/water-irrigation/dashboard', element: <Dashboard /> },
  { path: '/water-irrigation/schedules', element: <IrrigationSchedules /> },
  { path: '/water-irrigation/balance', element: <WaterBalance /> },
  { path: '/water-irrigation/moisture', element: <SoilMoisture /> },
];

export default waterIrrigationRoutes;