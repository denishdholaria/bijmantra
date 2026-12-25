import { describe, expect, it } from 'vitest';
import {
  OntologyExplorerError,
  PINNED_ONTOLOGIES,
  parseOntology,
  pinnedOntologyUrl,
  readTraitProposal,
  searchOntologyTerms,
  traitProposalLink,
} from './ontologyExplorer';

const source = PINNED_ONTOLOGIES.find((entry) => entry.code === 'TO')!;
const fixture = `format-version: 1.2
data-version: ${source.dataVersion}
ontology: to

[Term]
id: TO:0000001
name: leaf area
def: "Area of the leaf." []
synonym: "leaf surface" EXACT []
is_a: TO:0000010 ! plant morphology
relationship: part_of PO:0025034 ! leaf
is_a: BFO:0000001 ! entity

[Term]
id: TO:0000002
name: old area
is_obsolete: true

[Term]
id: BFO:0000001 ! entity

[Typedef]
id: part_of
name: part of
`;

describe('release-pinned Planteome workbench', () => {
  it('only uses immutable source commit URLs, never moving branches', () => {
    for (const entry of PINNED_ONTOLOGIES) {
      expect(pinnedOntologyUrl(entry)).toContain(`/${entry.commit}/${entry.filename}`);
      expect(pinnedOntologyUrl(entry)).not.toContain('/master/');
    }
  });

  it('parses native and imported terms, definitions, synonyms and asserted relationships', () => {
    const doc = parseOntology(fixture, source);
    expect(doc.nativeCount).toBe(2);
    expect(doc.obsoleteNativeCount).toBe(1);
    expect(doc.terms).toHaveLength(3);
    expect(doc.termsById.get('BFO:0000001')).toMatchObject({ name: 'entity', native: false });
    expect(doc.termsById.get('TO:0000001')).toMatchObject({
      name: 'leaf area',
      description: 'Area of the leaf.',
      native: true,
      parents: [{ relation: 'is_a', id: 'TO:0000010' }, { relation: 'part_of', id: 'PO:0025034' }, { relation: 'is_a', id: 'BFO:0000001' }],
    });
  });

  it('searches synonyms and identifiers without importing obsolete or foreign terms by default', () => {
    const doc = parseOntology(fixture, source);
    expect(searchOntologyTerms(doc, 'surface').terms.map((term) => term.id)).toEqual(['TO:0000001']);
    expect(searchOntologyTerms(doc, '').total).toBe(1);
    expect(searchOntologyTerms(doc, '', { includeImported: true, includeObsolete: true }).total).toBe(3);
    expect(searchOntologyTerms(doc, 'BFO').total).toBe(0);
  });

  it('rejects swapped ontology, wrong release and duplicate term IDs', () => {
    expect(() => parseOntology(fixture.replace('ontology: to', 'ontology: po'), source)).toThrow(OntologyExplorerError);
    expect(() => parseOntology(fixture.replace(source.dataVersion, 'releases/2024-01-01'), source)).toThrow(OntologyExplorerError);
    expect(() => parseOntology(fixture + '\n[Term]\nid: TO:0000001\nname: again\n', source)).toThrow(/duplicated/);
    expect(() => parseOntology(fixture + '\n[Term]\nid: BFO:0000001 ! other label\n', source)).toThrow(/duplicated/);
    expect(() => parseOntology(fixture.replace('id: TO:0000002\nname: old area', 'id: TO:0000002 ! old area'), source)).toThrow(/label/);
  });

  it('prepares only active native TO terms, without registering anything', () => {
    const doc = parseOntology(fixture, source);
    const path = traitProposalLink(doc, doc.termsById.get('TO:0000001')!);
    expect(path).toContain('/variables/setup?');
    const params = new URLSearchParams(path?.split('?')[1]);
    expect(readTraitProposal(params)).toEqual({ id: 'TO:0000001', name: 'leaf area', release: source.release });
    expect(traitProposalLink(doc, doc.termsById.get('TO:0000002')!)).toBeNull();
    expect(traitProposalLink(doc, doc.termsById.get('BFO:0000001')!)).toBeNull();
  });

  it('rejects forged release, non-TO ID and oversized proposal query fields', () => {
    const params = new URLSearchParams({ proposedTermId: 'TO:0000001', proposedTermName: 'plant height', proposedRelease: 'v2026-01-14' });
    expect(readTraitProposal(params)).not.toBeNull();
    params.set('proposedRelease', 'v9999-01-01');
    expect(readTraitProposal(params)).toBeNull();
    params.set('proposedRelease', source.release);
    params.set('proposedTermId', 'PO:0000001');
    expect(readTraitProposal(params)).toBeNull();
    params.set('proposedTermId', 'TO:0000001');
    params.set('proposedTermName', 'x'.repeat(1000));
    expect(readTraitProposal(params)).toBeNull();
  });
});
