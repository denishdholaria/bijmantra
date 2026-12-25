/**
 * VariableDetail render tests — traversal polish slice: the variable detail
 * reads the frozen by-publicId contract, renders refs verbatim with exact
 * copy, and reuses the existing 404/invalid states for unknown/garbage ids.
 */
import { describe, it, expect, vi } from 'vitest';
import { render, screen, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { MemoryRouter, Route, Routes } from 'react-router-dom';
import { VariableDetail } from './VariableDetail';

vi.mock(
  '@/capabilities/plant-breeding/phenotyping/data/ontologyVariables',
  async (importOriginal) => {
    const actual = await importOriginal<typeof import('@/capabilities/plant-breeding/phenotyping/data/ontologyVariables')>();
    return {
      ...actual,
      getOntologyVariable: vi.fn(async (publicId: string) => {
        if (publicId === '01999999-0000-7000-8000-000000000099') {
          const { OntologyApiError } = actual;
          throw new OntologyApiError('not_found', 'no ontology term with that id exists for this tenant', 404);
        }
        return {
          publicId: '01999999-0000-7000-8000-000000000001',
          code: 'V-HT',
          name: 'Height var',
          traitId: '01999999-0000-7000-8000-000000000011',
          methodId: '01999999-0000-7000-8000-000000000012',
          scaleId: '01999999-0000-7000-8000-000000000013',
          status: 'active',
          replayed: false,
        };
      }),
    };
  }
);

function renderAt(entry: string) {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
  });
  return render(
    <QueryClientProvider client={queryClient}>
      <MemoryRouter initialEntries={[entry]}>
        <Routes>
          <Route path="/variables/:id" element={<VariableDetail />} />
        </Routes>
      </MemoryRouter>
    </QueryClientProvider>
  );
}

describe('VariableDetail', () => {
  it('renders the variable with verbatim component refs', async () => {
    renderAt('/variables/01999999-0000-7000-8000-000000000001');
    await waitFor(() => expect(screen.getAllByText('V-HT')).toHaveLength(2));
    expect(screen.getByText('01999999-0000-7000-8000-000000000011')).toBeInTheDocument();
    expect(screen.getByText('01999999-0000-7000-8000-000000000012')).toBeInTheDocument();
    expect(screen.getByText('01999999-0000-7000-8000-000000000013')).toBeInTheDocument();
  });

  it('reuses the existing 404 state for unknown ids', async () => {
    renderAt('/variables/01999999-0000-7000-8000-000000000099');
    await waitFor(() => expect(screen.getByText('Variable Not Found')).toBeInTheDocument());
  });
});
