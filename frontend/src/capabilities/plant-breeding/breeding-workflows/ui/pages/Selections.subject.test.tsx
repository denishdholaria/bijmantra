/**
 * Selections subject-filter navigation tests — the verdicts-by-subject
 * slice: ?subjectRef= applies as the active exact-match filter on mount
 * (user input > nav context > default), user edits win afterwards.
 */
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { MemoryRouter } from 'react-router-dom';
import { Selections } from './Selections';

vi.mock(
  '@/capabilities/plant-breeding/breeding-workflows/data/selectionVerdicts',
  async (importOriginal) => {
    const actual = await importOriginal<typeof import('@/capabilities/plant-breeding/breeding-workflows/data/selectionVerdicts')>();
    return {
      ...actual,
      listSelectionVerdicts: vi.fn(async () => ({ data: [], pagination: { page: 1, pageSize: 20, total: 0 } })),
    };
  }
);

import { listSelectionVerdicts } from '@/capabilities/plant-breeding/breeding-workflows/data/selectionVerdicts';

const SUBJECT = '01999999-0000-7000-8000-000000000003';

function renderAt(entry: string) {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
  });
  return render(
    <QueryClientProvider client={queryClient}>
      <MemoryRouter initialEntries={[entry]}>
        <Selections />
      </MemoryRouter>
    </QueryClientProvider>
  );
}

describe('Selections subjectRef navigation context', () => {
  beforeEach(() => {
    vi.mocked(listSelectionVerdicts).mockClear();
  });

  it('applies ?subjectRef= as the active exact-match filter on mount', async () => {
    renderAt(`/selections?subjectRef=${SUBJECT}`);
    await waitFor(() => expect(listSelectionVerdicts).toHaveBeenCalled());
    expect(listSelectionVerdicts).toHaveBeenCalledWith(
      expect.objectContaining({ subjectRef: SUBJECT, page: 1 })
    );
    expect(screen.getByLabelText(/filter verdicts by subject/i)).toHaveValue(SUBJECT);
  });

  it('user edits win over carried filters', async () => {
    renderAt(`/selections?subjectRef=${SUBJECT}`);
    const input = screen.getByLabelText(/filter verdicts by subject/i);
    fireEvent.change(input, { target: { value: '01999999-0000-7000-8000-000000000004' } });
    expect(input).toHaveValue('01999999-0000-7000-8000-000000000004');
  });

  it('starts unfiltered without navigation context', async () => {
    renderAt('/selections');
    await waitFor(() => expect(listSelectionVerdicts).toHaveBeenCalled());
    const call = vi.mocked(listSelectionVerdicts).mock.calls[0]?.[0];
    expect(call?.subjectRef).toBeUndefined();
  });
});
