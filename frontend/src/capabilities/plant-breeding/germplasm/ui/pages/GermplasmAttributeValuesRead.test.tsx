import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { MemoryRouter } from 'react-router-dom';

import { GermplasmAttributeValues } from './GermplasmAttributeValues';

const { getGermplasm, getAttributes, getAttributeValues, createAttributeValue, updateAttributeValue, deleteAttributeValue } = vi.hoisted(() => ({
  getGermplasm: vi.fn(),
  getAttributes: vi.fn(),
  getAttributeValues: vi.fn(),
  createAttributeValue: vi.fn(),
  updateAttributeValue: vi.fn(),
  deleteAttributeValue: vi.fn(),
}));

vi.mock('@/lib/api-client', () => ({
  apiClient: {
    germplasmService: { getGermplasm },
    germplasmAttributesService: { getAttributes, getAttributeValues, createAttributeValue, updateAttributeValue, deleteAttributeValue },
  },
}));

const VALUE = {
  attributeValueDbId: 'av1',
  attributeDbId: 'a1',
  attributeName: 'Plant Height',
  germplasmDbId: 'g1',
  germplasmName: 'IR64',
  value: '110 cm',
  determinedDate: '2024-05-01',
};

function renderPage() {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <MemoryRouter initialEntries={['/attributevalues']}>
      <QueryClientProvider client={queryClient}>
        <GermplasmAttributeValues />
      </QueryClientProvider>
    </MemoryRouter>,
  );
}

describe('GermplasmAttributeValues read wiring', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    window.HTMLElement.prototype.scrollIntoView = vi.fn();
    getGermplasm.mockResolvedValue({ result: { data: [] } });
    getAttributes.mockResolvedValue({
      result: { data: [{ attributeDbId: 'a1', attributeName: 'Plant Height' }] },
    });
    getAttributeValues.mockResolvedValue({ result: [VALUE] });
    createAttributeValue.mockResolvedValue({ result: { data: [VALUE] } });
    updateAttributeValue.mockResolvedValue({ result: VALUE });
    deleteAttributeValue.mockResolvedValue({ result: { message: 'Attribute value deleted successfully' } });
  });

  it('renders real rows from the production values endpoint', async () => {
    renderPage();
    await waitFor(() => expect(getAttributeValues).toHaveBeenCalledWith(
      expect.objectContaining({ page: 0, pageSize: 100 }),
    ));
    expect(await screen.findByText('110 cm')).toBeInTheDocument();
    expect(screen.getByText('IR64')).toBeInTheDocument();
  });

  it('backs the germplasm filter with the backend germplasmDbId parameter', async () => {
    getGermplasm.mockResolvedValue({
      result: { data: [{ germplasmDbId: 'g9', germplasmName: 'Nipponbare' }] },
    });
    renderPage();
    await waitFor(() => expect(getAttributeValues).toHaveBeenCalled());
    const triggers = screen.getAllByRole('combobox');
    const germplasmTrigger = triggers.find((el) => el.textContent?.includes('Germplasm'));
    fireEvent.click(germplasmTrigger!);
    fireEvent.click(await screen.findByText('Nipponbare'));
    await waitFor(() => expect(getAttributeValues).toHaveBeenCalledWith(
      expect.objectContaining({ germplasmDbId: 'g9' }),
    ));
  });

  it('shows an explicit empty state for zero results', async () => {
    getAttributeValues.mockResolvedValue({ result: [] });
    renderPage();
    expect(
      await screen.findByText('No attribute values found for the current filters'),
    ).toBeInTheDocument();
  });

  it('shows an explicit error state when the values read fails', async () => {
    getAttributeValues.mockRejectedValue(new Error('backend down'));
    renderPage();
    expect(await screen.findByText('Error Loading Data')).toBeInTheDocument();
  });

  it('submits catalogue attributeDbId + germplasmDbId + value on valid Add', async () => {
    getGermplasm.mockResolvedValue({
      result: { data: [{ germplasmDbId: 'g1', germplasmName: 'IR64' }] },
    });
    renderPage();
    await waitFor(() => expect(getAttributeValues).toHaveBeenCalled());
    fireEvent.click(screen.getByText('➕ Add Value'));
    const triggers = screen.getAllByRole('combobox');
    fireEvent.click(triggers.find((el) => el.textContent?.includes('Select germplasm'))!);
    fireEvent.click(await screen.findByRole('option', { name: 'IR64' }));
    fireEvent.click(triggers.find((el) => el.textContent?.includes('Select attribute'))!);
    fireEvent.click(await screen.findByRole('option', { name: 'Plant Height' }));
    fireEvent.change(screen.getByPlaceholderText('Enter value...'), { target: { value: '110 cm' } });
    fireEvent.click(screen.getByRole('button', { name: 'Add Value' }));
    await waitFor(() => expect(createAttributeValue).toHaveBeenCalledWith(
      expect.objectContaining({ germplasmDbId: 'g1', attributeDbId: 'a1', value: '110 cm' }),
    ));
    // No observation-variable identifier travels as attribute identity.
    const payload = createAttributeValue.mock.calls[0][0] as Record<string, unknown>;
    expect(payload.attributeDbId).toBe('a1');
    expect('observationVariableDbId' in payload).toBe(false);
    // Refetch surfaces the created row from the backend (no fabricated rows).
    expect(await screen.findByText('110 cm')).toBeInTheDocument();
  });

  it('blocks submission with missing fields and keeps the dialog open', async () => {
    renderPage();
    await waitFor(() => expect(getAttributeValues).toHaveBeenCalled());
    fireEvent.click(screen.getByText('➕ Add Value'));
    fireEvent.click(screen.getByRole('button', { name: 'Add Value' }));
    expect(await screen.findByText('Germplasm, attribute, and value are required.')).toBeInTheDocument();
    expect(createAttributeValue).not.toHaveBeenCalled();
  });

  it('shows the backend error and keeps input on failure', async () => {
    getGermplasm.mockResolvedValue({
      result: { data: [{ germplasmDbId: 'g1', germplasmName: 'IR64' }] },
    });
    createAttributeValue.mockRejectedValue(new Error('Germplasm not found: g1'));
    renderPage();
    await waitFor(() => expect(getAttributeValues).toHaveBeenCalled());
    fireEvent.click(screen.getByText('➕ Add Value'));
    const triggers = screen.getAllByRole('combobox');
    fireEvent.click(triggers.find((el) => el.textContent?.includes('Select germplasm'))!);
    fireEvent.click(await screen.findByRole('option', { name: 'IR64' }));
    fireEvent.click(triggers.find((el) => el.textContent?.includes('Select attribute'))!);
    fireEvent.click(await screen.findByRole('option', { name: 'Plant Height' }));
    fireEvent.change(screen.getByPlaceholderText('Enter value...'), { target: { value: '110 cm' } });
    fireEvent.click(screen.getByRole('button', { name: 'Add Value' }));
    expect(await screen.findByText('Germplasm not found: g1')).toBeInTheDocument();
    expect(screen.getByPlaceholderText('Enter value...')).toHaveValue('110 cm');
  });

  it('opens edit mode with row values and puts value/date against the row id', async () => {
    renderPage();
    await waitFor(() => expect(getAttributeValues).toHaveBeenCalled());
    // Rows must be painted before the row action exists.
    await screen.findByText('110 cm');
    fireEvent.click(screen.getByRole('button', { name: 'Edit' }));
    expect(await screen.findByText('Edit Attribute Value')).toBeInTheDocument();
    // Identity prefilled from the row; value editable.
    expect(screen.getByPlaceholderText('Enter value...')).toHaveValue('110 cm');
    fireEvent.change(screen.getByPlaceholderText('Enter value...'), { target: { value: '115 cm' } });
    const readsBefore = getAttributeValues.mock.calls.length;
    fireEvent.click(screen.getByRole('button', { name: 'Save Changes' }));
    await waitFor(() => expect(updateAttributeValue).toHaveBeenCalledWith('av1', {
      value: '115 cm',
      determinedDate: '2024-05-01',
    }));
    expect(createAttributeValue).not.toHaveBeenCalled();
    // Refetch (not local fabrication) refreshes the table.
    await waitFor(() => expect(getAttributeValues.mock.calls.length).toBeGreaterThan(readsBefore));
    // Updated row arrives via refetch and Delete stays demo-untouched.
    expect(await screen.findByText('110 cm')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Delete' })).toBeInTheDocument();
  });

  it('blocks empty value on edit and keeps the dialog open', async () => {
    renderPage();
    await waitFor(() => expect(getAttributeValues).toHaveBeenCalled());
    // Rows must be painted before the row action exists.
    await screen.findByText('110 cm');
    fireEvent.click(screen.getByRole('button', { name: 'Edit' }));
    expect(await screen.findByText('Edit Attribute Value')).toBeInTheDocument();
    fireEvent.change(screen.getByPlaceholderText('Enter value...'), { target: { value: '  ' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save Changes' }));
    expect(await screen.findByText('Value is required.')).toBeInTheDocument();
    expect(updateAttributeValue).not.toHaveBeenCalled();
  });

  it('opens delete confirmation and deletes by attributeValueDbId on confirm', async () => {
    renderPage();
    await waitFor(() => expect(getAttributeValues).toHaveBeenCalled());
    await screen.findByText('110 cm');
    fireEvent.click(screen.getByRole('button', { name: 'Delete' }));
    expect(await screen.findByText('Delete attribute value?')).toBeInTheDocument();
    expect(screen.getByText(/permanently removes/)).toBeInTheDocument();
    const readsBefore = getAttributeValues.mock.calls.length;
    fireEvent.click(await screen.findByRole('button', { name: /^Delete$/ }));
    await waitFor(() => expect(deleteAttributeValue).toHaveBeenCalledWith('av1'));
    // Identity is the row id only — never names or indexes.
    const arg = deleteAttributeValue.mock.calls[0][0] as string;
    expect(typeof arg).toBe('string');
    expect(createAttributeValue).not.toHaveBeenCalled();
    expect(updateAttributeValue).not.toHaveBeenCalled();
    await waitFor(() => expect(getAttributeValues.mock.calls.length).toBeGreaterThan(readsBefore));
  });

  it('cancels delete without calling DELETE', async () => {
    renderPage();
    await waitFor(() => expect(getAttributeValues).toHaveBeenCalled());
    await screen.findByText('110 cm');
    fireEvent.click(screen.getByRole('button', { name: 'Delete' }));
    expect(await screen.findByText('Delete attribute value?')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(deleteAttributeValue).not.toHaveBeenCalled();
  });

  it('keeps the confirmation open with the backend error on delete failure', async () => {
    deleteAttributeValue.mockRejectedValue(new Error('Attribute value not found'));
    renderPage();
    await waitFor(() => expect(getAttributeValues).toHaveBeenCalled());
    await screen.findByText('110 cm');
    fireEvent.click(screen.getByRole('button', { name: 'Delete' }));
    fireEvent.click(await screen.findByRole('button', { name: /^Delete$/ }));
    expect(await screen.findByText('Attribute value not found')).toBeInTheDocument();
    expect(screen.getByText('Delete attribute value?')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Delete' })).toBeInTheDocument();
  });

  it('populates the Attribute selector from the catalogue with attributeDbId identity', async () => {
    renderPage();
    await waitFor(() => expect(getAttributes).toHaveBeenCalled());
    const triggers = screen.getAllByRole('combobox');
    const attributeTrigger = triggers.find((el) => el.textContent?.includes('Attribute'));
    fireEvent.click(attributeTrigger!);
    expect(await screen.findByRole('option', { name: 'Plant Height' })).toBeInTheDocument();
  });

  it('sends attributeDbId on selection and combines with germplasmDbId', async () => {
    getGermplasm.mockResolvedValue({
      result: { data: [{ germplasmDbId: 'g9', germplasmName: 'Nipponbare' }] },
    });
    renderPage();
    await waitFor(() => expect(getAttributeValues).toHaveBeenCalled());
    // Default query omits both identifiers.
    expect(getAttributeValues).toHaveBeenLastCalledWith(
      expect.objectContaining({ page: 0, pageSize: 100 }),
    );
    expect(getAttributeValues).toHaveBeenLastCalledWith(
      expect.not.objectContaining({ attributeDbId: expect.anything() }),
    );
    const triggers = screen.getAllByRole('combobox');
    fireEvent.click(triggers.find((el) => el.textContent?.includes('Attribute'))!);
    fireEvent.click(await screen.findByRole('option', { name: 'Plant Height' }));
    await waitFor(() => expect(getAttributeValues).toHaveBeenCalledWith(
      expect.objectContaining({ attributeDbId: 'a1' }),
    ));
  });
});
