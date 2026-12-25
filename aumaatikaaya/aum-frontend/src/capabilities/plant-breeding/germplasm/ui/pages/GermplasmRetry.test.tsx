import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { MemoryRouter } from 'react-router-dom';

import { Germplasm } from './Germplasm';

const { listGermplasmAccessions } = vi.hoisted(() => ({
  listGermplasmAccessions: vi.fn(),
}));

vi.mock('@/capabilities/plant-breeding/germplasm/data/germplasmAccessions', () => ({
  listGermplasmAccessions,
  isRetryableGermplasmError: (error: unknown) => {
    const e = error as { status?: unknown; code?: unknown };
    if (typeof e.status === 'number' || typeof e.code === 'string') {
      return e.status === 503 || e.code === 'transport_error' || e.code === 'not_ready';
    }
    return error instanceof TypeError;
  },
  GermplasmApiError: class extends Error {
    code: string;
    status: number;
    constructor(code: string, message: string, status: number) {
      super(message);
      this.code = code;
      this.status = status;
    }
  },
  formatGermplasmApiError: (error: unknown) => (error instanceof Error ? error.message : 'error'),
}));

function renderList() {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retryDelay: 0 } },
  });
  return render(
    <MemoryRouter initialEntries={['/germplasm']}>
      <QueryClientProvider client={queryClient}>
        <Germplasm />
      </QueryClientProvider>
    </MemoryRouter>,
  );
}

describe('Germplasm list retry boundary', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('does not retry a non-retryable contract error (single attempt)', async () => {
    const { GermplasmApiError } = await import(
      '@/capabilities/plant-breeding/germplasm/data/germplasmAccessions'
    );
    listGermplasmAccessions.mockRejectedValue(new GermplasmApiError('invalid_input', 'bad', 422));
    renderList();
    expect(await screen.findByText('Error Loading Accessions')).toBeInTheDocument();
    expect(listGermplasmAccessions).toHaveBeenCalledTimes(1);
  });

  it('retries a retryable transport failure through the shared predicate', async () => {
    const { GermplasmApiError } = await import(
      '@/capabilities/plant-breeding/germplasm/data/germplasmAccessions'
    );
    listGermplasmAccessions.mockRejectedValue(new GermplasmApiError('not_ready', 'down', 503));
    renderList();
    await waitFor(() => expect(listGermplasmAccessions.mock.calls.length).toBeGreaterThan(1), {
      timeout: 5000,
    });
  });
});
