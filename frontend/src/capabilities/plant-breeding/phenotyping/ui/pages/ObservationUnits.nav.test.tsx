/**
 * ObservationUnits study-filter navigation tests — the study-scoped traversal
 * slice: ?studyRef= applies as the active exact-match filter on mount (user
 * input > nav context > default), user edits win afterwards.
 */
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { MemoryRouter } from 'react-router-dom';
import { ObservationUnits } from './ObservationUnits';

vi.mock(
  '@/capabilities/plant-breeding/phenotyping/data/phenotypeObservations',
  async (importOriginal) => {
    const actual = await importOriginal<typeof import('@/capabilities/plant-breeding/phenotyping/data/phenotypeObservations')>();
    return {
      ...actual,
      listPhenotypeUnits: vi.fn(async () => ({ data: [], pagination: { page: 1, pageSize: 50, total: 0 } })),
    };
  }
);

import { listPhenotypeUnits } from '@/capabilities/plant-breeding/phenotyping/data/phenotypeObservations';

const STUDY = '01999999-0000-7000-8000-000000000001';

function renderAt(entry: string) {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
  });
  return render(
    <QueryClientProvider client={queryClient}>
      <MemoryRouter initialEntries={[entry]}>
        <ObservationUnits />
      </MemoryRouter>
    </QueryClientProvider>
  );
}

describe('ObservationUnits studyRef navigation context', () => {
  beforeEach(() => {
    vi.mocked(listPhenotypeUnits).mockClear();
  });

  it('applies ?studyRef= as the active exact-match filter on mount', async () => {
    renderAt(`/observationunits?studyRef=${STUDY}`);
    await waitFor(() => expect(listPhenotypeUnits).toHaveBeenCalled());
    expect(listPhenotypeUnits).toHaveBeenCalledWith(
      expect.objectContaining({ studyRef: STUDY, page: 1 })
    );
    expect(screen.getByLabelText(/filter by study ref/i)).toHaveValue(STUDY);
  });

  it('user edits win over carried filters', async () => {
    renderAt(`/observationunits?studyRef=${STUDY}`);
    const input = screen.getByLabelText(/filter by study ref/i);
    fireEvent.change(input, { target: { value: '01999999-0000-7000-8000-000000000002' } });
    expect(input).toHaveValue('01999999-0000-7000-8000-000000000002');
  });

  it('starts unfiltered without navigation context', async () => {
    renderAt('/observationunits');
    await waitFor(() => expect(listPhenotypeUnits).toHaveBeenCalled());
    const call = vi.mocked(listPhenotypeUnits).mock.calls[0]?.[0];
    expect(call?.studyRef).toBeUndefined();
  });
});
