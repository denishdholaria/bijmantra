import { RouteObject } from 'react-router-dom';
import { AgronomyProvider } from '@/capabilities/field-research/field/state/AgronomyContext';
import { Outlet } from 'react-router-dom';

// Pages — migrated from divisions/agronomy/pages → capabilities/field/ui/pages/agronomy
import CropList from '../ui/pages/agronomy/CropList';
import CropForm from '../ui/pages/agronomy/CropForm';
import CropDetail from '../ui/pages/agronomy/CropDetail';
import FieldList from '../ui/pages/agronomy/FieldList';
import FieldForm from '../ui/pages/agronomy/FieldForm';
import FieldDetail from '../ui/pages/agronomy/FieldDetail';
import SoilProfileList from '../ui/pages/agronomy/SoilProfileList';
import SoilProfileForm from '../ui/pages/agronomy/SoilProfileForm';
import SoilProfileDetail from '../ui/pages/agronomy/SoilProfileDetail';
import SeasonList from '../ui/pages/agronomy/SeasonList';
import SeasonForm from '../ui/pages/agronomy/SeasonForm';
import SeasonDetail from '../ui/pages/agronomy/SeasonDetail';
import FarmingPracticeList from '../ui/pages/agronomy/FarmingPracticeList';
import FarmingPracticeForm from '../ui/pages/agronomy/FarmingPracticeForm';
import FarmingPracticeDetail from '../ui/pages/agronomy/FarmingPracticeDetail';

const AgronomyLayout = () => (
  <AgronomyProvider>
    <Outlet />
  </AgronomyProvider>
);

export const agronomyRoutes: RouteObject[] = [
  {
    path: 'agronomy',
    element: <AgronomyLayout />,
    children: [
      // Crops
      { path: 'crops', element: <CropList /> },
      { path: 'crops/new', element: <CropForm /> },
      { path: 'crops/:id', element: <CropDetail /> },
      { path: 'crops/:id/edit', element: <CropForm /> },

      // Fields
      { path: 'fields', element: <FieldList /> },
      { path: 'fields/new', element: <FieldForm /> },
      { path: 'fields/:id', element: <FieldDetail /> },
      { path: 'fields/:id/edit', element: <FieldForm /> },

      // Soil Profiles
      { path: 'soil-profiles', element: <SoilProfileList /> },
      { path: 'soil-profiles/new', element: <SoilProfileForm /> },
      { path: 'soil-profiles/:id', element: <SoilProfileDetail /> },
      { path: 'soil-profiles/:id/edit', element: <SoilProfileForm /> },

      // Seasons
      { path: 'seasons', element: <SeasonList /> },
      { path: 'seasons/new', element: <SeasonForm /> },
      { path: 'seasons/:id', element: <SeasonDetail /> },
      { path: 'seasons/:id/edit', element: <SeasonForm /> },

      // Farming Practices
      { path: 'practices', element: <FarmingPracticeList /> },
      { path: 'practices/new', element: <FarmingPracticeForm /> },
      { path: 'practices/:id', element: <FarmingPracticeDetail /> },
      { path: 'practices/:id/edit', element: <FarmingPracticeForm /> },
    ]
  }
];
