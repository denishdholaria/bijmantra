import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { MemoryRouter, Route, Routes } from 'react-router-dom';
import { readSheet } from 'read-excel-file/browser';
import { TraitDictionaryPreview } from './TraitDictionaryPreview';
import { Variables } from './Variables';
import { listOntologyVariables } from '../../data/ontologyVariables';
import { fieldMeasurements } from '../../data/fieldMeasurements';

vi.mock('read-excel-file/browser', () => ({ readSheet: vi.fn() }));

vi.mock('../../data/fieldMeasurements', () => ({
  fieldMeasurements: {
    vocabulary: vi.fn(async (kind: string) => [{
      id: kind, name: kind, unit: 'cm', data_type: 'Numerical',
    }]),
    addStandardVariable: vi.fn(async () => ({ id: 'variable-id' })),
  },
}));

vi.mock('../../data/ontologyVariables', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../../data/ontologyVariables')>();
  const empty = { data: [], pagination: { page: 1, pageSize: 100, total: 0 } };
  return {
    ...actual,
    listOntologyTraits: vi.fn(async () => empty),
    listOntologyMethods: vi.fn(async () => empty),
    listOntologyScales: vi.fn(async () => empty),
    listOntologyVariables: vi.fn(async () => empty),
  };
});

const headers = ['Variable name', 'Variable label', 'Variable status', 'Institution',
  'Scientist', 'Date', 'Language', 'Crop', 'Entity', 'Attribute', 'Trait name',
  'Trait class', 'Trait description', 'Main trait abbreviation', 'Trait status',
  'Method name', 'Method class', 'Method description', 'Method Abbreviation',
  'Scale name', 'Scale Abbreviation', 'Scale class'];
const row = ['PH_M_cm', 'Plant height in centimetres', 'Recommended', 'Institute',
  'Researcher', '04/07/2024', 'EN', 'Cotton', 'Plant', 'height', 'Plant height',
  'Morphological', 'Distance from soil to apex.', 'PH', 'Recommended',
  'Ruler measurement', 'Measurement', 'Measure with ruler.', 'M',
  'cm', 'cm', 'Numerical'];

function show(entry: string, initialState?: unknown) {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
  });
  return render(
    <QueryClientProvider client={client}>
      <MemoryRouter initialEntries={[{ pathname: entry, state: initialState }]}>
        <Routes>
          <Route path="/variables/td-preview" element={<TraitDictionaryPreview />} />
          <Route path="/variables" element={<Variables />} />
        </Routes>
      </MemoryRouter>
    </QueryClientProvider>,
  );
}

describe('Trait Dictionary to in-tenant variable draft', () => {
  beforeEach(() => { vi.clearAllMocks(); });

  it('prepares one checked source row but requires three tenant refs and explicit scientist review', async () => {
    vi.mocked(readSheet).mockResolvedValueOnce([headers, row] as never);
    show('/variables/td-preview');
    fireEvent.change(screen.getByLabelText(/Excel template/i), {
      target: { files: [new File(['fixture'], 'cotton-td.xlsm')] },
    });
    const prepare = await screen.findByRole('link', { name: 'Prepare variable from worksheet row 2' });
    fireEvent.click(prepare);

    expect(await screen.findByText(/Review Trait Dictionary candidate/)).toBeInTheDocument();
    expect(screen.getByLabelText('Variable name')).toHaveValue('PH_M_cm — Plant height in centimetres');
    await screen.findByRole('option', { name: 'scales (cm)' });
    fireEvent.change(screen.getByLabelText('Vocabulary trait'), { target: { value: 'traits' } });
    fireEvent.change(screen.getByLabelText('Measurement method'), { target: { value: 'methods' } });
    fireEvent.change(screen.getByLabelText('Numerical scale'), { target: { value: 'scales' } });
    expect(screen.getByRole('button', { name: 'Record Variable' })).toBeDisabled();
    expect(fieldMeasurements.addStandardVariable).not.toHaveBeenCalled();

    fireEvent.click(screen.getByLabelText(/I reviewed the source row/i));
    fireEvent.click(screen.getByRole('button', { name: 'Record Variable' }));
    await waitFor(() => expect(fieldMeasurements.addStandardVariable).toHaveBeenCalledWith({
      name: 'PH_M_cm — Plant height in centimetres',
      trait_id: 'traits',
      method_id: 'methods',
      scale_id: 'scales',
    }, expect.anything()));
    const collect = await screen.findByRole('link', { name: 'Choose a study for observation collection' });
    expect(collect).toHaveAttribute('href', '/studies');
  });

  it('never prepares a candidate from a workbook with blocking QC errors', async () => {
    vi.mocked(readSheet).mockResolvedValueOnce([headers, row, row] as never);
    show('/variables/td-preview');
    fireEvent.change(screen.getByLabelText(/Excel template/i), {
      target: { files: [new File(['fixture'], 'duplicate.xlsm')] },
    });
    await screen.findByText(/Correct the errors in the source workbook/);
    expect(screen.queryByRole('link', { name: /Prepare variable from worksheet row/i })).not.toBeInTheDocument();
    expect(fieldMeasurements.addStandardVariable).not.toHaveBeenCalled();
  });

  it('keeps the quality preview reachable when the native alias returns a bare list', async () => {
    vi.mocked(listOntologyVariables).mockImplementationOnce(async () => JSON.parse('[]'));
    show('/variables');
    await screen.findByRole('heading', { name: 'No Variables Yet' });
    expect(screen.getByRole('link', { name: 'Check Trait Dictionary' })).toBeVisible();
  });

  it('does not trust arbitrary router state as a valid reviewed candidate', () => {
    show('/variables', {
      origin: 'td52-variable-candidate', row: 2, code: '=FORMULA()',
      name: 'Unsafe value', traitName: 'Height', methodName: 'Ruler',
      scaleName: 'cm', methodClass: 'Measurement', scaleClass: 'Numerical', growthStage: '',
    });
    expect(screen.getByLabelText('Code *')).toHaveValue('');
    expect(screen.queryByText(/Review Trait Dictionary candidate/)).not.toBeInTheDocument();
    expect(fieldMeasurements.addStandardVariable).not.toHaveBeenCalled();
  });
});
