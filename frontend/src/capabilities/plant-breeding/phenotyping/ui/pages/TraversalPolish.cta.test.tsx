/**
 * Traversal-polish CTA tests: unit rows link to the filtered observations
 * list carrying the exact unit code; verdict detail links to related
 * verdicts carrying the exact subjectRef. No UUID is transformed.
 */
import { describe, it, expect, vi } from 'vitest';
import { render, screen, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { MemoryRouter, Route, Routes } from 'react-router-dom';
import { ObservationUnits } from '@/capabilities/plant-breeding/phenotyping/ui/pages/ObservationUnits';
import { Observations } from '@/capabilities/plant-breeding/phenotyping/ui/pages/Observations';
import { SelectionDetail } from '@/capabilities/plant-breeding/breeding-workflows/ui/pages/SelectionDetail';

vi.mock(
  '@/capabilities/plant-breeding/phenotyping/data/phenotypeObservations',
  async (importOriginal) => {
    const actual = await importOriginal<typeof import('@/capabilities/plant-breeding/phenotyping/data/phenotypeObservations')>();
    return {
      ...actual,
      listPhenotypeUnits: vi.fn(async () => ({
        data: [
          {
            publicId: '01999999-0000-7000-8000-000000000021',
            code: 'U-7',
            name: 'Plot 7',
            level: null,
            germplasmRef: null,
            studyRef: null,
            replayed: false,
          },
        ],
        pagination: { page: 1, pageSize: 50, total: 1 },
      })),
      listPhenotypeObservations: vi.fn(async () => ({
        data: [
          {
            publicId: '01999999-0000-7000-8000-000000000041',
            code: 'O-3',
            value: '9.5',
            observedAt: null,
            unitRef: '01999999-0000-7000-8000-000000000021',
            variableRef: '01999999-0000-7000-8000-000000000001',
            replayed: false,
          },
        ],
        pagination: { page: 1, pageSize: 50, total: 1 },
      })),
    };
  }
);

vi.mock(
  '@/capabilities/plant-breeding/breeding-workflows/data/selectionVerdicts',
  async (importOriginal) => {
    const actual = await importOriginal<typeof import('@/capabilities/plant-breeding/breeding-workflows/data/selectionVerdicts')>();
    return {
      ...actual,
      getSelectionVerdict: vi.fn(async () => ({
        publicId: '01999999-0000-7000-8000-000000000031',
        code: 'SEL-9',
        name: 'Advance row 9',
        subjectRef: '01999999-0000-7000-8000-000000000003',
        decision: 'advance',
        replayed: false,
      })),
    };
  }
);

function renderWithClient(children: React.ReactNode, entry: string, route: string) {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
  });
  return render(
    <QueryClientProvider client={queryClient}>
      <MemoryRouter initialEntries={[entry]}>
        <Routes>
          <Route path={route} element={<>{children}</>} />
        </Routes>
      </MemoryRouter>
    </QueryClientProvider>
  );
}

describe('traversal polish CTAs', () => {
  it('unit row View Observations carries the exact unit code', async () => {
    renderWithClient(<ObservationUnits />, '/observationunits', '/observationunits');
    const link = await screen.findByRole('link', { name: 'View Observations' });
    expect(link.getAttribute('href')).toBe('/observations?unitCode=U-7');
  });

  it('verdict detail Related Verdicts carries the exact subjectRef', async () => {
    renderWithClient(
      <SelectionDetail />,
      '/selections/01999999-0000-7000-8000-000000000031',
      '/selections/:id',
    );
    const link = await screen.findByRole('link', { name: 'Related Verdicts' });
    expect(link.getAttribute('href')).toBe(
      '/selections?subjectRef=01999999-0000-7000-8000-000000000003',
    );
  });

  it('observation rows link the variableRef to the variable detail', async () => {
    renderWithClient(<Observations />, '/observations', '/observations');
    const link = await screen.findByRole('link', { name: '01999999…' });
    expect(link.getAttribute('href')).toBe('/variables/01999999-0000-7000-8000-000000000001');
  });
});
