import { describe, expect, it, vi, beforeEach } from 'vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { OntologyWorkbench } from './OntologyWorkbench';
import { loadPinnedOntology, parseOntology, PINNED_ONTOLOGIES } from '../../data/ontologyExplorer';

vi.mock('../../data/ontologyExplorer', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../../data/ontologyExplorer')>();
  return { ...actual, loadPinnedOntology: vi.fn() };
});

const source = PINNED_ONTOLOGIES.find((entry) => entry.code === 'TO')!;
const document = parseOntology(`format-version: 1.2
data-version: ${source.dataVersion}
ontology: to

[Term]
id: TO:0000001
name: plant height
is_a: TO:0000020 ! height trait
`, source);

function show() {
  return render(<MemoryRouter><OntologyWorkbench /></MemoryRouter>);
}

describe('OntologyWorkbench scientist flow', () => {
  beforeEach(() => vi.resetAllMocks());

  it('loads terms, searches and links to existing Variable Setup without registering', async () => {
    vi.mocked(loadPinnedOntology).mockResolvedValue(document);
    show();
    fireEvent.click(screen.getByRole('button', { name: 'Load pinned release' }));
    expect(await screen.findByText(/1 native terms verified/)).toBeInTheDocument();
    fireEvent.change(screen.getByLabelText(/Search identifier, name or synonym/), { target: { value: 'plant height' } });
    fireEvent.click(screen.getByRole('button', { name: /plant height.*TO:0000001/ }));
    const link = screen.getByRole('link', { name: 'Prepare trait in Variable Setup' });
    expect(link.getAttribute('href')).toContain('/variables/setup?proposedTermId=TO%3A0000001');
    expect(link.getAttribute('href')).toContain('proposedRelease=v2026-01-14');
    expect(loadPinnedOntology).toHaveBeenCalledOnce();
  });

  it('shows a failure without creating fake terms', async () => {
    vi.mocked(loadPinnedOntology).mockRejectedValue(new Error('Checksum mismatch'));
    show();
    fireEvent.click(screen.getByRole('button', { name: 'Load pinned release' }));
    await waitFor(() => expect(screen.getByRole('alert')).toHaveTextContent('Checksum mismatch'));
    expect(screen.queryByRole('link', { name: 'Prepare trait in Variable Setup' })).not.toBeInTheDocument();
  });
});
