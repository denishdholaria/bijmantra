import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { MemoryRouter } from 'react-router-dom';

import { GermplasmComparison } from './GermplasmComparison';

const { listGermplasm, compare, listTraits } = vi.hoisted(() => ({
  listGermplasm: vi.fn(),
  compare: vi.fn(),
  listTraits: vi.fn(),
}));

vi.mock('@/lib/api-client', () => ({
  apiClient: {
    germplasmComparisonService: { listGermplasm, compare, listTraits },
  },
}));

function renderPage() {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <MemoryRouter initialEntries={['/germplasm-comparison']}>
      <QueryClientProvider client={queryClient}>
        <GermplasmComparison />
      </QueryClientProvider>
    </MemoryRouter>,
  );
}

describe('GermplasmComparison traits wiring', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    listGermplasm.mockResolvedValue({
      data: [1, 2, 3].map((n) => ({
        id: `g${n}`,
        name: `Germplasm ${n}`,
        accession: `ACC-00${n}`,
        traits: { t1: 6 + n },
      })),
      total: 3,
    });
    listTraits.mockResolvedValue({
      data: [{ id: 't1', name: 'Grain Yield', unit: 't/ha', type: 'numeric', higher_is_better: true }],
    });
  });

  it('invokes the existing listTraits operation and renders trait rows', async () => {
    renderPage();
    await waitFor(() => expect(listTraits).toHaveBeenCalled());
    expect(await screen.findByText('Grain Yield')).toBeInTheDocument();
  });
});
