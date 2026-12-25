import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { readSheet } from 'read-excel-file/browser';
import { TraitDictionaryPreview } from './TraitDictionaryPreview';

vi.mock('read-excel-file/browser', () => ({ readSheet: vi.fn() }));

const HEADERS = ['Variable name', 'Variable label', 'Variable status', 'Institution',
  'Scientist', 'Date', 'Language', 'Crop', 'Entity', 'Attribute', 'Trait name',
  'Trait class', 'Trait description', 'Main trait abbreviation', 'Trait status',
  'Method name', 'Method class', 'Method description', 'Method Abbreviation',
  'Scale name', 'Scale Abbreviation', 'Scale class'];
const VALID = ['PH_M_cm', 'Plant height in centimetres', 'Recommended', 'Institute',
  'Researcher', '04/07/2024', 'EN', 'Cotton', 'Plant', 'height', 'Plant height',
  'Morphological', 'Distance from ground to apex.', 'PH', 'Recommended',
  'Ruler measurement', 'Measurement', 'Measure with ruler.', 'M',
  'cm', 'cm', 'Numerical'];

describe('TraitDictionaryPreview', () => {
  beforeEach(() => { vi.clearAllMocks(); });

  it('reads the source sheet and shows a preview without registering any data', async () => {
    // readSheet has both schema and matrix overloads; mock the matrix return.
    vi.mocked(readSheet).mockResolvedValueOnce([HEADERS, VALID] as never);
    render(<MemoryRouter><TraitDictionaryPreview /></MemoryRouter>);
    const file = new File(['placeholder'], 'trait-dictionary.xlsm',
      { type: 'application/vnd.ms-excel.sheet.macroEnabled.12' });
    fireEvent.change(screen.getByLabelText(/Excel template/i), { target: { files: [file] } });
    await waitFor(() => expect(screen.getByText('Plant height in centimetres')).toBeInTheDocument());
    expect(vi.mocked(readSheet)).toHaveBeenCalledWith(file, 'Template for submission', { trim: false });
    expect(screen.getByText(/macro-enabled file \(macros not executed\)/i)).toBeInTheDocument();
    expect(screen.getAllByText('0', { selector: 'p' })).toHaveLength(2);
    expect(screen.getByRole('button', { name: 'Export findings as CSV' })).toBeDisabled();
  });

  it('shows a clear error if a file lacks the submission worksheet', async () => {
    vi.mocked(readSheet).mockRejectedValueOnce(new Error('Sheet not found'));
    render(<MemoryRouter><TraitDictionaryPreview /></MemoryRouter>);
    fireEvent.change(screen.getByLabelText(/Excel template/i),
      { target: { files: [new File(['broken'], 'invalid.xlsx')] } });
    expect(await screen.findByRole('alert')).toHaveTextContent('Sheet not found');
  });

  it('rejects non-workbook files without parsing', async () => {
    render(<MemoryRouter><TraitDictionaryPreview /></MemoryRouter>);
    fireEvent.change(screen.getByLabelText(/Excel template/i),
      { target: { files: [new File(['text'], 'notes.csv')] } });
    expect(await screen.findByRole('alert')).toHaveTextContent('Choose a .xlsx or .xlsm workbook.');
    expect(readSheet).not.toHaveBeenCalled();
  });
});
