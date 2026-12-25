import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { MemoryRouter } from 'react-router-dom';

import { GermplasmSearch } from './GermplasmSearch';

const { listGermplasmAccessions, getGermplasmFilterValues } = vi.hoisted(() => ({
  listGermplasmAccessions: vi.fn(),
  getGermplasmFilterValues: vi.fn(),
}));

vi.mock('@/capabilities/plant-breeding/germplasm/data/germplasmAccessions', () => ({
  listGermplasmAccessions,
  getGermplasmFilterValues,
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

vi.mock('@/platform/ai-runtime/usePublishReevuTaskContext', () => ({
  usePublishReevuTaskContext: vi.fn(),
}));

function row(number: string, publicId: string, name = 'Sharbati') {
  return {
    publicId,
    accessionNumber: number,
    accessionName: name,
    genus: 'Triticum',
    species: 'aestivum',
    instituteCode: 'JNKVV',
    originCountry: 'IND',
    biologicalStatus: '500',
    pedigreeRefs: [],
    replayed: false,
  };
}

function pageOf(rows: ReturnType<typeof row>[], total: number, page = 1) {
  return { data: rows, pagination: { page, pageSize: 20, total } };
}

function renderPage() {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retryDelay: 0 } } });
  return render(
    <MemoryRouter initialEntries={['/germplasm-search']}>
      <QueryClientProvider client={queryClient}>
        <GermplasmSearch />
      </QueryClientProvider>
    </MemoryRouter>,
  );
}

describe('GermplasmSearch Rust-first boundary', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    getGermplasmFilterValues.mockResolvedValue({
      genus: ['Oryza', 'Triticum'],
      species: ['aestivum', 'sativa'],
      origins: ['IND', 'PHL'],
      institutes: ['IRRI', 'JNKVV'],
    });
  });

  it('renders Rust rows keyed by canonical publicId with server total', async () => {
    listGermplasmAccessions.mockResolvedValue(
      pageOf([row('DEMO-MP-001', 'pid-mp'), row('DEMO-UP-001', 'pid-up')], 2),
    );
    renderPage();

    expect(await screen.findByText('2 germplasm found · page 1 of 1')).toBeInTheDocument();
    const links = await screen.findAllByRole('link', { name: 'DEMO-MP-001' });
    expect(links[0]).toHaveAttribute('href', '/germplasm/pid-mp');
    // Rust contract call carries search/filter/pagination to the cell endpoint.
    expect(listGermplasmAccessions).toHaveBeenCalledWith(
      expect.objectContaining({ page: 1, pageSize: 20 }),
    );
  });

  it('keeps duplicate names separately selectable by canonical identity', async () => {
    listGermplasmAccessions.mockResolvedValue(
      pageOf([row('DEMO-MP-001', 'pid-mp'), row('DEMO-UP-001', 'pid-up')], 2),
    );
    renderPage();
    const cards = await screen.findAllByText('Sharbati');
    expect(cards).toHaveLength(2);

    fireEvent.click(screen.getByText('DEMO-MP-001').closest('div[class*="cursor-pointer"]')!);
    fireEvent.click(screen.getByText('DEMO-UP-001').closest('div[class*="cursor-pointer"]')!);
    expect(await screen.findByText('Add to List (2)')).toBeInTheDocument();
  });

  it('paginates through the Rust total instead of client length', async () => {
    listGermplasmAccessions.mockImplementation((opts: { page?: number }) =>
      opts.page === 2
        ? Promise.resolve(pageOf([row('DEMO-UP-001', 'pid-up')], 25, 2))
        : Promise.resolve(pageOf([row('DEMO-MP-001', 'pid-mp')], 25, 1)),
    );
    renderPage();
    expect(await screen.findByText('25 germplasm found · page 1 of 2')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'Next' }));
    await waitFor(() =>
      expect(listGermplasmAccessions).toHaveBeenCalledWith(expect.objectContaining({ page: 2 })),
    );
    expect(await screen.findByText('DEMO-UP-001')).toBeInTheDocument();
  });

  it('shows the zero-result state on empty Rust pages', async () => {
    listGermplasmAccessions.mockResolvedValue(pageOf([], 0));
    renderPage();
    expect(await screen.findByText('No Results Found')).toBeInTheDocument();
  });

  it('surfaces Rust errors with a working retry', async () => {
    const { GermplasmApiError } = await import(
      '@/capabilities/plant-breeding/germplasm/data/germplasmAccessions'
    );
    const failure = new GermplasmApiError('storage_unavailable', 'down', 503);
    // Initial attempt + the query's single retry both fail, so the error
    // alert renders; the manual Retry refetch then succeeds.
    listGermplasmAccessions
      .mockRejectedValueOnce(failure)
      .mockRejectedValueOnce(failure)
      .mockResolvedValueOnce(pageOf([row('DEMO-MP-001', 'pid-mp', 'IR64')], 1));
    renderPage();

    expect(await screen.findByText(/Failed to load germplasm data/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Retry' }));
    expect(await screen.findByText('DEMO-MP-001')).toBeInTheDocument();
    expect(listGermplasmAccessions).toHaveBeenCalledTimes(3);
  });
});
