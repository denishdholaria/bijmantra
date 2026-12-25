/**
 * Read-only, release-pinned OBO (Open Biomedical Ontologies) term exploration.
 * The source manifest is pinned to PLANT-002 in bijmantra-library. Never turns a
 * source label match into a canonical trait equivalence or published variable.
 */

export interface PinnedOntology {
  code: 'PO' | 'TO' | 'PECO' | 'PSO';
  title: string;
  ontologyId: string;
  release: string;
  commit: string;
  repository: string;
  filename: string;
  dataVersion: string;
  bytes: number;
  sha256: string;
}

export const PINNED_ONTOLOGIES: readonly PinnedOntology[] = [
  {
    code: 'PO', title: 'Plant Ontology', ontologyId: 'po', release: 'v2026-01-09',
    commit: 'fb1d146b95d6bfe141992d6a219b891fdef2dc54', repository: 'Planteome/plant-ontology',
    filename: 'po.obo', dataVersion: 'releases/2026-01-09', bytes: 1338438,
    sha256: 'd90949737a9925bdb775ba7dd4a9521cb63ca4acd40211e4c7661655f379f4c9',
  },
  {
    code: 'TO', title: 'Plant Trait Ontology', ontologyId: 'to', release: 'v2026-01-14',
    commit: 'bfaf67ed28d7021f4be9619162f309529c64e9c0', repository: 'Planteome/plant-trait-ontology',
    filename: 'to.obo', dataVersion: 'releases/2026-01-14', bytes: 946875,
    sha256: 'e8c8ca6304cf51118605d356a02ec13213f205f5df747bc022df17c23ce8137a',
  },
  {
    code: 'PECO', title: 'Plant Experimental Conditions Ontology', ontologyId: 'peco', release: 'v2025-12-02',
    commit: '9a3d3715d5bbe53ea50fb74cb06b79822d236725', repository: 'Planteome/plant-experimental-conditions-ontology',
    filename: 'peco.obo', dataVersion: 'releases/2025-12-02', bytes: 422850,
    sha256: 'ec5d762eeeb5a5ab04a52fb696ef5fb1ab16fbeb791ecee3e6e822777962d20d',
  },
  {
    code: 'PSO', title: 'Plant Stress Ontology', ontologyId: 'pso', release: 'v2026-01-08',
    commit: 'acb79f0447e35a77d9ecc888dd5bed5dd73e750e', repository: 'Planteome/plant-stress-ontology',
    filename: 'pso.obo', dataVersion: 'releases/2026-01-08', bytes: 1957904,
    sha256: '80310c24bc728143212c66ebd0a454740a5636c76040118edd7b259fef1847f0',
  },
];

export interface OntologyTerm {
  id: string;
  name: string;
  description: string;
  synonyms: string[];
  parents: Array<{ relation: 'is_a' | 'part_of'; id: string }>;
  obsolete: boolean;
  native: boolean;
}

export interface OntologyDocument {
  source: PinnedOntology;
  terms: OntologyTerm[];
  termsById: Map<string, OntologyTerm>;
  nativeCount: number;
  obsoleteNativeCount: number;
}

export class OntologyExplorerError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'OntologyExplorerError';
  }
}

/** Avoid unsafe moving-branch URLs; code/commit fields are fixed in the shipped manifest. */
export function pinnedOntologyUrl(source: PinnedOntology): string {
  return `https://raw.githubusercontent.com/${source.repository}/${source.commit}/${source.filename}`;
}

export function parseOntology(text: string, source: PinnedOntology): OntologyDocument {
  const normalized = text.replace(/^\uFEFF/, '').replace(/\r\n?/g, '\n');
  const sections = normalized.split(/\n(?=\[(?:Term|Typedef|Instance)\]\n)/);
  const header = sections.shift() ?? '';
  const readHeader = (name: string): string | undefined =>
    header.split('\n').find((line) => line.startsWith(`${name}: `))?.slice(name.length + 2).trim();
  if (readHeader('format-version') !== '1.2'
    || readHeader('ontology') !== source.ontologyId
    || readHeader('data-version') !== source.dataVersion) {
    throw new OntologyExplorerError('The selected ontology file does not match the locked ontology identity and release.');
  }

  const terms: OntologyTerm[] = [];
  const termsById = new Map<string, OntologyTerm>();
  const nativePrefix = `${source.code}:`;
  let obsoleteNativeCount = 0;
  for (const section of sections) {
    if (!section.startsWith('[Term]\n')) continue;
    const lines = section.split('\n');
    const field = (key: string): string | undefined => lines.find((line) => line.startsWith(`${key}: `))?.slice(key.length + 2).trim();
    const idField = field('id')?.match(/^([^\s!]+)(?:\s+!\s*(.*))?$/);
    const id = idField?.[1];
    const native = id?.startsWith(nativePrefix) ?? false;
    // The pinned TO release carries imported stubs with their display label
    // in the ID comment and no separate name tag.
    const name = field('name') ?? (native ? undefined : idField?.[2]?.trim());
    if (!id || !name || termsById.has(id)) {
      throw new OntologyExplorerError('Ontology contains a missing or duplicated term identifier or label.');
    }
    const obsolete = field('is_obsolete') === 'true';
    const parents: OntologyTerm['parents'] = [];
    const synonyms: string[] = [];
    for (const line of lines) {
      if (line.startsWith('is_a: ')) {
        const parent = line.slice(6).split(/[ !\t]/)[0];
        if (parent) parents.push({ relation: 'is_a', id: parent });
      } else if (line.startsWith('relationship: part_of ')) {
        const parent = line.slice('relationship: part_of '.length).split(/[ !\t]/)[0];
        if (parent) parents.push({ relation: 'part_of', id: parent });
      } else if (line.startsWith('synonym: "')) {
        const match = line.match(/^synonym: "((?:[^"\\]|\\.)*)"/);
        if (match) synonyms.push(match[1]);
      }
    }
    const definition = field('def')?.match(/^"((?:[^"\\]|\\.)*)"/)?.[1] ?? '';
    const term: OntologyTerm = { id, name, description: definition, synonyms, parents, native, obsolete };
    termsById.set(id, term);
    terms.push(term);
    if (native && obsolete) obsoleteNativeCount++;
  }
  const nativeCount = terms.filter((term) => term.native).length;
  if (nativeCount === 0) throw new OntologyExplorerError('The ontology release has no terms in its native namespace.');
  return { source, terms, termsById, nativeCount, obsoleteNativeCount };
}

export async function loadPinnedOntology(
  source: PinnedOntology,
  options: { signal?: AbortSignal; file?: File } = {},
): Promise<OntologyDocument> {
  const bytes = options.file
    ? await options.file.arrayBuffer()
    : await (async () => {
      const response = await fetch(pinnedOntologyUrl(source), { signal: options.signal });
      if (!response.ok) throw new OntologyExplorerError(`Unable to download ontology (${response.status}).`);
      return response.arrayBuffer();
    })();
  if (bytes.byteLength !== source.bytes) {
    throw new OntologyExplorerError('The ontology file size differs from the pinned source release.');
  }
  if (!globalThis.crypto?.subtle) {
    throw new OntologyExplorerError('Secure browser hashing is unavailable. Open the application over HTTPS or localhost.');
  }
  const digest = new Uint8Array(await globalThis.crypto.subtle.digest('SHA-256', bytes));
  const hex = Array.from(digest, (value) => value.toString(16).padStart(2, '0')).join('');
  if (hex !== source.sha256) {
    throw new OntologyExplorerError('The file does not match the immutable source checksum; nothing was imported.');
  }
  const text = new TextDecoder('utf-8', { fatal: true }).decode(bytes);
  return parseOntology(text, source);
}

export function searchOntologyTerms(
  document: OntologyDocument,
  query: string,
  options: { includeImported?: boolean; includeObsolete?: boolean; limit?: number } = {},
): { terms: OntologyTerm[]; total: number } {
  const needle = query.trim().toLocaleLowerCase();
  const matches: OntologyTerm[] = [];
  let total = 0;
  const limit = Math.max(0, Math.min(options.limit ?? 50, 200));
  for (const term of document.terms) {
    if (!options.includeImported && !term.native) continue;
    if (!options.includeObsolete && term.obsolete) continue;
    if (needle && ![term.id, term.name, ...term.synonyms].some((label) => label.toLocaleLowerCase().includes(needle))) continue;
    total++;
    if (matches.length < limit) matches.push(term);
  }
  return { terms: matches, total };
}

/** These links are only suggestions; the existing editor still requires explicit user action. */
export function traitProposalLink(document: OntologyDocument, term: OntologyTerm): string | null {
  if (document.source.code !== 'TO' || !term.native || term.obsolete) return null;
  const params = new URLSearchParams({
    proposedTermId: term.id,
    proposedTermName: term.name,
    proposedRelease: document.source.release,
  });
  return `/variables/setup?${params.toString()}`;
}

export function readTraitProposal(query: URLSearchParams): { id: string; name: string; release: string } | null {
  const id = query.get('proposedTermId') ?? '';
  const name = query.get('proposedTermName') ?? '';
  const release = query.get('proposedRelease') ?? '';
  const to = PINNED_ONTOLOGIES.find((source) => source.code === 'TO');
  if (!to || !/^TO:\d{7}$/.test(id) || !name.trim() || name.length > 160 || release !== to.release) return null;
  return { id, name: name.trim(), release };
}
