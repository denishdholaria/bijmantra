import { fireEvent, render, screen } from '@testing-library/react';
import { MemoryRouter, useLocation } from 'react-router-dom';
import { describe, expect, it, vi } from 'vitest';

import { MahasarthiStrata } from './MahasarthiStrata';

vi.mock('framer-motion', () => ({
  AnimatePresence: ({ children }: { children: React.ReactNode }) => <>{children}</>,
  motion: {
    div: ({ children, ...props }: React.HTMLAttributes<HTMLDivElement>) => <div {...props}>{children}</div>,
    button: ({ children, ...props }: React.ButtonHTMLAttributes<HTMLButtonElement>) => (
      <button {...props}>{children}</button>
    ),
  },
}));

vi.mock('@/platform/workspace', () => ({
  useDivisionRegistry: () => ({
    navigableDivisions: [
      {
        id: 'home',
        name: 'Home',
        description: 'Dashboard',
        icon: 'Home',
        route: '/dashboard',
        requiredPermissions: [],
        status: 'active',
        version: '1.0.0',
        sections: [
          { id: 'dashboard', name: 'Dashboard', route: '/dashboard', isAbsolute: true },
        ],
      },
      {
        id: 'dead-app',
        name: 'Dead App',
        description: 'No route registered',
        icon: 'Wheat',
        route: '/market-economics',
        requiredPermissions: [],
        status: 'active',
        version: '1.0.0',
        sections: [
          { id: 'prices', name: 'Prices', route: '/market-economics/prices', isAbsolute: true },
        ],
      },
    ],
  }),
  evaluateCapabilityNavigationNode: () => ({ allowed: true }),
}));

vi.mock('@/platform/workspace/workspaceStore', () => ({
  useActiveWorkspace: () => null,
  useWorkspaceStore: () => null,
}));

vi.mock('@/platform/workspace/dockStore', () => ({
  useDockStore: () => ({ pinnedItems: [], recentItems: [] }),
}));

vi.mock('@/platform/workspace/futureDivisions', () => ({
  futureDivisions: [
    {
      id: 'aquaculture',
      name: 'Aquaculture & Fisheries',
      description: 'Fish production',
      icon: 'Fish',
      route: '/aquaculture',
      timeline: '2029+',
    },
    {
      id: 'sustainability',
      name: 'Sustainability',
      description: 'Carbon tracking',
      icon: 'Leaf',
      route: '/sustainability',
      timeline: '2027-2028',
    },
    {
      id: 'water-irrigation',
      name: 'Water & Irrigation',
      description: 'Irrigation scheduling',
      icon: 'Droplets',
      route: '/water-irrigation',
      timeline: 'Q1-Q2 2027',
    },
  ],
}));

vi.mock('@/platform/compute/systemStore', () => ({
  useSystemStore: () => () => {},
}));

vi.mock('@/platform/auth/capabilityAccessStore', () => ({
  useCapabilityAccessStore: () => ({}),
}));

vi.mock('@/app/routing', () => ({
  createAppRoutes: () => [
    { path: '/dashboard' },
    { path: '/sustainability' },
    { path: '/water-irrigation' },
  ],
}));

function CurrentPath() {
  return <span data-testid="current-path">{useLocation().pathname}</span>;
}

describe('MahasarthiStrata availability split', () => {
  it('renders live apps above the roadmap divider and disables dead entries', () => {
    render(
      <MemoryRouter initialEntries={['/dashboard']}>
        <MahasarthiStrata isOpen={true} onClose={vi.fn()} />
      </MemoryRouter>,
    );

    expect(screen.getByText('Available now')).toBeInTheDocument();
    expect(screen.getByText(/In development — roadmap/)).toBeInTheDocument();

    // Live entry is an enabled button
    expect(screen.getByRole('button', { name: /Home/ })).toBeEnabled();
    // Roadmap entries never navigate
    expect(screen.getByRole('button', { name: /Dead App/ })).toBeDisabled();
    expect(screen.getByRole('button', { name: /Aquaculture/ })).toBeDisabled();
    expect(screen.getByRole('button', { name: /Sustainability/ })).toBeEnabled();
    expect(screen.getByRole('button', { name: /Water & Irrigation/ })).toBeEnabled();
    expect(screen.getAllByText('Preview')).toHaveLength(2);
  });

  it.each([
    ['Sustainability', '/sustainability'],
    ['Water & Irrigation', '/water-irrigation'],
  ])('opens the registered %s roadmap root as a direct route', (label, path) => {
    render(
      <MemoryRouter initialEntries={['/dashboard']}>
        <CurrentPath />
        <MahasarthiStrata isOpen={true} onClose={vi.fn()} />
      </MemoryRouter>,
    );

    fireEvent.click(screen.getByRole('button', { name: new RegExp(label) }));

    expect(screen.getByTestId('current-path')).toHaveTextContent(path);
  });
});
