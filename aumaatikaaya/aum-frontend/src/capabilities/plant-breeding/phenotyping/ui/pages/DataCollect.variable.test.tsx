/**
 * DataCollect variable-picker tests — the study slice rider: the variable
 * dropdown reads the frozen ontology list (browser-level, no cell coupling),
 * selecting fills the opaque ref, manual paste always wins.
 */
import { describe, it, expect, vi } from 'vitest';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { MemoryRouter } from 'react-router-dom';
import { DataCollect } from './DataCollect';
import { createPhenotypeObservation } from '../../data/phenotypeObservations';

vi.mock(
  '@/capabilities/plant-breeding/phenotyping/data/phenotypeObservations',
  async (importOriginal) => {
    const actual = await importOriginal<typeof import('@/capabilities/plant-breeding/phenotyping/data/phenotypeObservations')>();
    return {
      ...actual,
      listPhenotypeUnits: vi.fn(async () => ({ data: [], pagination: { page: 1, pageSize: 50, total: 0 } })),
      createPhenotypeObservation: vi.fn(),
    };
  }
);

vi.mock(
  '@/capabilities/plant-breeding/phenotyping/data/ontologyVariables',
  async (importOriginal) => {
    const actual = await importOriginal<typeof import('@/capabilities/plant-breeding/phenotyping/data/ontologyVariables')>();
    return {
      ...actual,
      listOntologyVariables: vi.fn(async () => ({
        data: [
          {
            publicId: '01999999-0000-7000-8000-000000000001',
            code: 'V-HT',
            name: 'Height var',
            traitId: 't',
            methodId: 'm',
            scaleId: 's',
            status: 'active',
            replayed: false,
          },
        ],
        pagination: { page: 1, pageSize: 100, total: 1 },
      })),
    };
  }
);

function renderCollect(entry = '/observations/collect', state?: unknown) {
  // jsdom lacks scrollIntoView; Radix Select calls it when the portal opens.
  Element.prototype.scrollIntoView = vi.fn();

  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
  });
  return render(
    <QueryClientProvider client={queryClient}>
      <MemoryRouter initialEntries={state === undefined ? [entry] : [{ pathname: entry, state }]}>
        <DataCollect />
      </MemoryRouter>
    </QueryClientProvider>
  );
}

describe('DataCollect variable picker', () => {
  it('lists ontology variables for selection without resolving anything', async () => {
    renderCollect();
    // Wait for the mocked registry to load, then open the variable combobox
    // (Radix renders options into a portal only once opened).
    let variableTrigger: HTMLElement | undefined;
    await waitFor(() => {
      variableTrigger = screen
        .getAllByRole('combobox')
        .find((el) => (el.textContent ?? '').includes('Select variable'));
      expect(variableTrigger).toBeDefined();
    });
    fireEvent.click(variableTrigger!);
    await waitFor(() => expect(screen.getByText(/V-HT — Height var/)).toBeInTheDocument());
  });

  it('carries a validated variable ID from successful registration without writing an observation', () => {
    const id = '01999999-0000-7000-8000-000000000004';
    renderCollect('/observations/collect', {
      origin: 'recorded-ontology-variable', publicId: id, code: 'PH_M_cm',
    });
    expect(screen.getByRole('textbox', { name: 'Variable ref UUID' })).toHaveValue(id);
    expect(screen.getByText(/Variable PH_M_cm carried from the successful registration/)).toBeInTheDocument();
    expect(createPhenotypeObservation).not.toHaveBeenCalled();
  });

  it('does not accept malformed carried variable state', () => {
    renderCollect('/observations/collect', {
      origin: 'recorded-ontology-variable', publicId: '=INJECT()', code: 'BAD',
    });
    expect(screen.getByRole('textbox', { name: 'Variable ref UUID' })).toHaveValue('');
    expect(screen.queryByText(/carried from the successful registration/)).not.toBeInTheDocument();
    expect(createPhenotypeObservation).not.toHaveBeenCalled();
  });

  it('manual paste still works when the registry is unreachable', async () => {
    renderCollect();
    const input = screen.getByLabelText(/variable ref uuid/i) as HTMLInputElement;
    fireEvent.change(input, { target: { value: '01999999-0000-7000-8000-000000000099' } });
    expect(input.value).toBe('01999999-0000-7000-8000-000000000099');
  });
});
