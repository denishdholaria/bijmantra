/**
 * Browser-side Planteome workbench within the existing phenotyping ownership.
 * Terms are read-only and verified against bijmantra-library PLANT-002.
 * Registration always happens in the existing authenticated Variable Setup UI.
 */
import { useEffect, useMemo, useRef, useState } from 'react';
import { Link } from 'react-router-dom';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import {
  PINNED_ONTOLOGIES,
  loadPinnedOntology,
  searchOntologyTerms,
  traitProposalLink,
  type OntologyDocument,
  type PinnedOntology,
} from '../../data/ontologyExplorer';

export function OntologyWorkbench() {
  const [sourceCode, setSourceCode] = useState<PinnedOntology['code']>('TO');
  const source = PINNED_ONTOLOGIES.find((entry) => entry.code === sourceCode)!;
  const [loaded, setLoaded] = useState<OntologyDocument | null>(null);
  const [filter, setFilter] = useState('');
  const [includeObsolete, setIncludeObsolete] = useState(false);
  const [includeImported, setIncludeImported] = useState(false);
  const [selectedId, setSelectedId] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const controller = useRef<AbortController | null>(null);
  useEffect(() => () => controller.current?.abort(), []);

  const results = useMemo(
    () => loaded ? searchOntologyTerms(loaded, filter, { includeImported, includeObsolete }) : { terms: [], total: 0 },
    [loaded, filter, includeImported, includeObsolete],
  );
  const selected = loaded?.termsById.get(selectedId) ?? null;
  const setupLink = selected && loaded ? traitProposalLink(loaded, selected) : null;

  const chooseSource = (code: PinnedOntology['code']) => {
    controller.current?.abort();
    setSourceCode(code);
    setLoaded(null);
    setSelectedId('');
    setError('');
    setBusy(false);
    setFilter('');
  };

  const load = async (file?: File) => {
    controller.current?.abort();
    const next = new AbortController();
    controller.current = next;
    setBusy(true);
    setError('');
    setLoaded(null);
    setSelectedId('');
    try {
      const document = await loadPinnedOntology(source, { file, signal: next.signal });
      if (!next.signal.aborted) {
        setLoaded(document);
        setFilter('');
      }
    } catch (cause) {
      if (!next.signal.aborted) setError(cause instanceof Error ? cause.message : 'Unable to load ontology.');
    } finally {
      if (!next.signal.aborted) setBusy(false);
    }
  };

  return (
    <Card>
      <CardHeader>
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <CardTitle>Reference ontology explorer</CardTitle>
            <CardDescription className="mt-1">Search real release-pinned terms and prepare a trait candidate. Nothing is registered automatically.</CardDescription>
          </div>
          <Badge variant="outline">Research workbench</Badge>
        </div>
      </CardHeader>
      <CardContent className="space-y-5">
        <div className="flex flex-wrap items-end gap-3">
          <div className="space-y-2 min-w-[240px] flex-1">
            <Label htmlFor="planteome-source">Reference ontology</Label>
            <select
              id="planteome-source"
              className="h-10 w-full rounded-md border border-input bg-background px-3 text-sm"
              value={sourceCode}
              onChange={(event) => chooseSource(event.target.value as PinnedOntology['code'])}
            >
              {PINNED_ONTOLOGIES.map((entry) => (
                <option key={entry.code} value={entry.code}>{entry.code} — {entry.title}</option>
              ))}
            </select>
          </div>
          <Button type="button" onClick={() => void load()} disabled={busy}>
            {busy ? 'Loading source…' : 'Load pinned release'}
          </Button>
          <div className="space-y-1">
            <Label htmlFor="planteome-file">Or select downloaded file</Label>
            <Input
              id="planteome-file"
              type="file"
              accept=".obo,text/plain"
              className="max-w-[270px]"
              disabled={busy}
              onChange={(event) => {
                const file = event.target.files?.[0];
                if (file) void load(file);
                event.target.value = '';
              }}
            />
          </div>
        </div>
        <p className="text-xs text-muted-foreground">
          Source: {source.title}, {source.release}. Verified bytes are processed locally in your browser; no ontology terms are uploaded to BijMantra.
          {' '}<a className="underline" href={`https://github.com/${source.repository}/tree/${source.commit}`} target="_blank" rel="noopener noreferrer">View pinned source</a>.
        </p>
        {error && <p role="alert" className="rounded-md border border-destructive/30 p-3 text-sm text-destructive">{error}</p>}
        {loaded && (
          <>
            <div role="status" className="rounded-md border bg-muted/30 p-3 text-sm">
              <strong>{loaded.nativeCount.toLocaleString()} native terms verified</strong> against the PLANT-002 checksum.
              {' '}{loaded.obsoleteNativeCount} native terms are marked obsolete; imported external terms are not shown by default.
            </div>
            <div className="flex flex-wrap gap-4 items-end">
              <div className="min-w-[220px] flex-1 space-y-2">
                <Label htmlFor="planteome-term-search">Search identifier, name or synonym</Label>
                <Input
                  id="planteome-term-search"
                  placeholder="e.g. leaf area, drought, TO:000..."
                  value={filter}
                  onChange={(event) => { setFilter(event.target.value); setSelectedId(''); }}
                />
              </div>
              <label className="flex items-center gap-2 text-sm">
                <input type="checkbox" checked={includeObsolete} onChange={(event) => setIncludeObsolete(event.target.checked)} />
                Include obsolete
              </label>
              <label className="flex items-center gap-2 text-sm">
                <input type="checkbox" checked={includeImported} onChange={(event) => setIncludeImported(event.target.checked)} />
                Include imported terms
              </label>
            </div>
            <p className="text-xs text-muted-foreground">Showing {results.terms.length} of {results.total} matching terms. Search to narrow the first 50.</p>
            <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
              <div className="rounded-md border max-h-[350px] overflow-y-auto" aria-label="Ontology search results">
                {results.total === 0 && <p className="p-4 text-sm text-muted-foreground">No terms match your search.</p>}
                {results.terms.map((term) => (
                  <button
                    type="button"
                    key={term.id}
                    aria-pressed={selectedId === term.id}
                    onClick={() => setSelectedId(term.id)}
                    className={`block w-full text-left border-b last:border-b-0 p-3 hover:bg-muted/50 ${selectedId === term.id ? 'bg-muted' : ''}`}
                  >
                    <span className="font-medium text-sm">{term.name}</span>
                    <span className="block text-xs text-muted-foreground font-mono">{term.id}{term.obsolete ? ' · obsolete' : ''}{!term.native ? ' · imported' : ''}</span>
                  </button>
                ))}
              </div>
              <div className="rounded-md border p-4 space-y-3 min-h-[160px]">
                {!selected && <p className="text-sm text-muted-foreground">Select a term to inspect its definition and parent relationships.</p>}
                {selected && (
                  <>
                    <div>
                      <h3 className="font-semibold">{selected.name}</h3>
                      <p className="text-xs font-mono text-muted-foreground">{selected.id}</p>
                    </div>
                    {selected.obsolete && <Badge variant="destructive">Obsolete — do not propose</Badge>}
                    <p className="text-sm">{selected.description || 'No definition provided by this release.'}</p>
                    {selected.synonyms.length > 0 && <p className="text-xs text-muted-foreground">Synonyms: {selected.synonyms.slice(0, 8).join(', ')}</p>}
                    <div>
                      <p className="text-xs font-semibold mb-2">Direct asserted relationships</p>
                      {selected.parents.length === 0 ? <p className="text-xs text-muted-foreground">No direct parent relationships in this file.</p> : (
                        <ul className="space-y-1">
                          {selected.parents.map((ref, index) => (
                            <li key={`${ref.relation}-${ref.id}-${index}`} className="text-xs">
                              <span className="text-muted-foreground">{ref.relation.replace('_', ' ')}:</span>{' '}
                              {loaded.termsById.get(ref.id)?.name || ref.id} <span className="font-mono text-muted-foreground">({ref.id})</span>
                            </li>
                          ))}
                        </ul>
                      )}
                    </div>
                    {setupLink ? (
                      <Button asChild size="sm"><Link to={setupLink}>Prepare trait in Variable Setup</Link></Button>
                    ) : (
                      <p className="text-xs text-muted-foreground">This term is context/reference information, not automatically a measurable trait. Only active native Plant Trait Ontology terms can prefill trait proposals.</p>
                    )}
                  </>
                )}
              </div>
            </div>
          </>
        )}
      </CardContent>
    </Card>
  );
}
