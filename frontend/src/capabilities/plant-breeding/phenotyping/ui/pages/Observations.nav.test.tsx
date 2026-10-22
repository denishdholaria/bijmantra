/**
 * Observations list navigation-context tests — deep-link filters apply on
 * mount exactly as if the user had typed them (user input > nav context >
 * default), and stay user-owned afterwards.
 */
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { MemoryRouter } from 'react-router-dom';
import { Observations } from './Observations';

vi.mock(
  '@/capabilities/plant-breeding/phenotyping/data/phenotypeObservations',
  async (importOriginal) => {
    const actual = await importOriginal<typeof import('@/capabilities/plant-breeding/phenotyping/data/phenotypeObservations')>();
    return {
      ...actual,
      listPhenotypeObservations: vi.fn(async () => ({ data: [], pagination: { page: 1, pageSize: 50, total: 0 } })),
    };
  }
);

import { listPhenotypeObservations } from '@/capabilities/plant-breeding/phenotyping/data/phenotypeObservations';

function renderAt(entry: string) {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
  });
  return render(
    <QueryClientProvider client={queryClient}>
      <MemoryRouter initialEntries={[entry]}>
        <Observations />
      </MemoryRouter>
    </QueryClientProvider>
  );
}

describe('Observations navigation context', () => {
  beforeEach(() => {
    vi.mocked(listPhenotypeObservations).mockClear();
  });

  it('applies ?unitCode= as the active filter on mount', async () => {
    renderAt('/observations?unitCode=PLOT-13');
    await waitFor(() => expect(listPhenotypeObservations).toHaveBeenCalled());
    expect(listPhenotypeObservations).toHaveBeenCalledWith(
      expect.objectContaining({ unitCode: 'PLOT-13', page: 1 })
    );
    expect(screen.getByLabelText(/filter by unit code/i)).toHaveValue('PLOT-13');
  });

  it('user edits win over carried filters', async () => {
    renderAt('/observations?unitCode=PLOT-13');
    const input = screen.getByLabelText(/filter by unit code/i);
    fireEvent.change(input, { target: { value: 'PLOT-99' } });
    expect(input).toHaveValue('PLOT-99');
  });

  it('starts unfiltered without navigation context', async () => {
    renderAt('/observations');
    await waitFor(() => expect(listPhenotypeObservations).toHaveBeenCalled());
    expect(listPhenotypeObservations).toHaveBeenCalledWith(
      expect.objectContaining({ page: 1 })
    );
    const call = vi.mocked(listPhenotypeObservations).mock.calls[0]?.[0];
    expect(call?.unitCode).toBeUndefined();
  });
});
