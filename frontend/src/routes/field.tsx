import { RouteObject } from 'react-router-dom';
import { FieldDashboard } from '@/capabilities/field-research/field/ui/pages/FieldDashboard';
import { FieldScan } from '@/capabilities/field-research/field/ui/pages/FieldScan';
import { FieldSync } from '@/capabilities/field-research/field/ui/pages/FieldSync';

export const fieldRoutes: RouteObject[] = [
  {
    path: '/field/dashboard',
    element: <FieldDashboard />
  },
  {
    path: '/field/scan',
    element: <FieldScan />
  },
  {
    path: '/field/sync',
    element: <FieldSync />
  }
];
