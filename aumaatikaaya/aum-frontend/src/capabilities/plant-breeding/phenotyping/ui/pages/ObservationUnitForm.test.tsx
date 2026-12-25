import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { MemoryRouter } from 'react-router-dom';

import { ObservationUnitForm } from './ObservationUnitForm';

const { listGermplasmAccessions, listTrialStudies } = vi.hoisted(() => ({
  listGermplasmAccessions: vi.fn(),
  listTrialStudies: vi.fn(),
}));

vi.mock('@/capabilities/plant-breeding/germplasm/data/germplasmAccessions', () => ({
  listGermplasmAccessions,
}));

vi.mock('@/capabilities/plant-breeding/trials/data/trialRecords', () => ({
  listTrialStudies,
}));

vi.mock('@/capabilities/plant-breeding/phenotyping/data/phenotypeObservations', () => ({
  createPhenotypeUnit: vi.fn(),
  formatPhenotypeApiError: (error: unknown) => (error instanceof Error ? error.message : 'error'),
  isRetryablePhenotypeError: () => false,
  PhenotypeApiError: class extends Error {},
}));

function renderForm() {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <MemoryRouter>
      <QueryClientProvider client={queryClient}>
        <ObservationUnitForm />
      </QueryClientProvider>
    </MemoryRouter>,
  );
}

describe('ObservationUnitForm release pickers', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    listGermplasmAccessions.mockResolvedValue({ data: [], pagination: { page: 1, pageSize: 100, total: 0 } });
    listTrialStudies.mockResolvedValue({ data: [], pagination: { page: 1, pageSize: 100, total: 0 } });
  });

  it('shows an explicit retryable study-list failure instead of an empty registry', async () => {
    listTrialStudies.mockRejectedValue(new Error('study registry unavailable'));

    renderForm();

    expect(await screen.findByText('Study list unavailable.')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Retry' })).toBeInTheDocument();
    expect(screen.queryByText('No studies in the first 100 records; paste an exact UUID or refine from trial studies.')).not.toBeInTheDocument();
  });
});
