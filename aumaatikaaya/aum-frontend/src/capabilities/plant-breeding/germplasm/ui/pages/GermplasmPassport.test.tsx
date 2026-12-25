import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { MemoryRouter } from 'react-router-dom';

import { GermplasmPassport } from './GermplasmPassport';

const { getGermplasmAccession, getGermplasmAccessionByNumber } = vi.hoisted(() => ({
  getGermplasmAccession: vi.fn(),
  getGermplasmAccessionByNumber: vi.fn(),
}));

vi.mock('@/capabilities/plant-breeding/germplasm/data/germplasmAccessions', () => ({
  getGermplasmAccession,
  getGermplasmAccessionByNumber,
  BIOLOGICAL_STATUSES: [],
  STORAGE_TYPES: [],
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

const ACCESSION = {
  publicId: '018f5f31-a61b-7cc2-9f6e-6f7a8d000001',
  accessionNumber: 'ACC-001',
  accessionName: 'Test Accession',
  genus: 'Oryza',
  species: 'sativa',
  subtaxa: undefined,
  instituteCode: 'IRRI',
  originCountry: 'PHL',
  acquisitionDate: '20200115',
  biologicalStatus: undefined,
  storageType: undefined,
  pedigreeRefs: ['ACC-000'],
  replayed: false,
};

function renderPassport(initialEntries: string[] = ['/germplasm-passport']) {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <MemoryRouter initialEntries={initialEntries}>
      <QueryClientProvider client={queryClient}>
        <GermplasmPassport />
      </QueryClientProvider>
    </MemoryRouter>,
  );
}

describe('GermplasmPassport', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    getGermplasmAccession.mockResolvedValue(ACCESSION);
    getGermplasmAccessionByNumber.mockResolvedValue(ACCESSION);
  });

  it('shows the lookup empty state with no backend call and no mock rows', () => {
    renderPassport();
    expect(screen.getByText('Enter an accession number to view its passport')).toBeInTheDocument();
    expect(screen.queryByText('Nipponbare')).not.toBeInTheDocument();
    expect(screen.queryByText('IR64')).not.toBeInTheDocument();
    expect(screen.queryByText('Chinese Spring')).not.toBeInTheDocument();
    expect(getGermplasmAccession).not.toHaveBeenCalled();
    expect(getGermplasmAccessionByNumber).not.toHaveBeenCalled();
  });

  it('reads by publicId from navigation context with the exact identity', async () => {
    renderPassport(['/germplasm-passport?publicId=018f5f31-a61b-7cc2-9f6e-6f7a8d000001']);
    await waitFor(() => expect(getGermplasmAccession).toHaveBeenCalledWith('018f5f31-a61b-7cc2-9f6e-6f7a8d000001'));
    expect(getGermplasmAccessionByNumber).not.toHaveBeenCalled();
    expect(await screen.findByText('ACC-001')).toBeInTheDocument();
    expect(screen.getByText('Oryza sativa')).toBeInTheDocument();
    expect(screen.getByText('ACC-000')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Print' })).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Export' })).not.toBeInTheDocument();
  });

  it('prefers publicId over number when both are present', async () => {
    renderPassport(['/germplasm-passport?publicId=uuid-1&number=ACC-001']);
    await waitFor(() => expect(getGermplasmAccession).toHaveBeenCalledWith('uuid-1'));
    expect(getGermplasmAccessionByNumber).not.toHaveBeenCalled();
  });

  it('looks up a typed accession number through by-number', async () => {
    renderPassport();
    fireEvent.change(screen.getByLabelText('Accession number'), { target: { value: 'ACC-001' } });
    fireEvent.click(screen.getByText('Look up passport'));
    await waitFor(() => expect(getGermplasmAccessionByNumber).toHaveBeenCalledWith('ACC-001'));
    expect(await screen.findByText('Test Accession')).toBeInTheDocument();
  });

  it('shows a loading state while the read is pending', () => {
    getGermplasmAccessionByNumber.mockReturnValue(new Promise(() => {}));
    const { container } = renderPassport(['/germplasm-passport?number=ACC-001']);
    expect(container.querySelector('.animate-pulse')).not.toBeNull();
    expect(screen.queryByText('ACC-001')).not.toBeInTheDocument();
  });

  it('shows an explicit not-found error state', async () => {
    const { GermplasmApiError } = await import(
      '@/capabilities/plant-breeding/germplasm/data/germplasmAccessions'
    );
    getGermplasmAccessionByNumber.mockRejectedValue(new GermplasmApiError('not_found', 'missing', 404));
    renderPassport(['/germplasm-passport?number=GHOST-1']);
    expect(await screen.findByText('Accession Not Found')).toBeInTheDocument();
    expect(screen.getByText('code: not_found')).toBeInTheDocument();
  });

  it('shows a generic error state with retry', async () => {
    getGermplasmAccession.mockRejectedValue(new Error('boom'));
    renderPassport(['/germplasm-passport?publicId=uuid-9']);
    expect(await screen.findByText('Error Loading Passport')).toBeInTheDocument();
    expect(screen.getByText('boom')).toBeInTheDocument();
    expect(screen.getByText('Retry')).toBeInTheDocument();
  });
});
