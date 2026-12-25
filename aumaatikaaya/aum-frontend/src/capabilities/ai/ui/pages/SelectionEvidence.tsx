/**
 * Selection Evidence — composed REEVU retrieval over frozen contracts.
 *
 * Asks one deterministic question shape ("What evidence bears on selection
 * verdict <code>?") through the retrieval boundary, which composes the
 * breeding verdict, its subject (cross or accession), trial context,
 * phenotype observations, and ontology variables via their declared REST
 * contracts. Every fact renders with its provenance trail (source cell,
 * endpoint, schema, response digest); unresolvable-but-lawful references
 * render as opaque citations with the limitation stated in the answer text.
 * This page explains evidence — it never recommends, ranks, mutates, or
 * resolves opaque references. Unknown verdicts yield an explicit
 * zero-answer; unparseable questions are 422 upstream.
 *
 * Deliberately outside the ReevuChat workbench runtime: one question shape,
 * one answer, no chat system.
 */
import { useEffect, useRef, useState } from 'react';
import { readNavParam } from '@/shared/lib/nav-params';
import { useMutation } from '@tanstack/react-query';
import { Link, useSearchParams } from 'react-router-dom';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Badge } from '@/components/ui/badge';
import { CopyButton } from '@/components/ui/copy-button';
import { Skeleton } from '@/components/ui/skeleton';
import {
  ReevuApiError,
  askReevu,
  formatReevuApiError,
  isRetryableReevuError,
  isSelectionAnswer,
  type SelectionAnswer,
  type SelectionEvidenceItem,
} from '@/capabilities/ai/data/reevuAnswers';

const KIND_LABELS: Record<SelectionEvidenceItem['kind'], string> = {
  verdict: 'Verdict',
  cross: 'Cross',
  accession: 'Accession',
  trial: 'Trial',
  study: 'Study',
  observation: 'Observation',
  variable: 'Variable',
};

const DECISION_STYLES: Record<string, string> = {
  advance: 'bg-emerald-600 text-white',
  reject: 'bg-red-600 text-white',
  hold: 'bg-amber-500 text-white',
  release: 'bg-blue-600 text-white',
};

/**
 * Deep link for a resolved evidence item. Direct detail routes where they
 * exist; the documented list/filter fallback where only list contracts exist
 * (trial/study have no detail route — G2); no link for unresolved items
 * (kind unknown or code unavailable — nothing honest to point at).
 */
function recordLink(item: SelectionEvidenceItem): string | null {
  if (item.unresolved) return null;
  switch (item.kind) {
    case 'verdict':
      return `/selections/${encodeURIComponent(item.publicId)}`;
    case 'cross':
      return `/crosses/${encodeURIComponent(item.publicId)}`;
    case 'accession':
      return `/germplasm/${encodeURIComponent(item.publicId)}`;
    case 'trial':
      return `/trial-studies?trialCode=${encodeURIComponent(item.code)}`;
    case 'study':
      return `/trial-studies?search=${encodeURIComponent(item.code)}`;
    case 'observation':
      return `/observations?search=${encodeURIComponent(item.code)}`;
    case 'variable':
      return `/variables?search=${encodeURIComponent(item.code)}`;
    default:
      return null;
  }
}

function EvidenceRow({ item }: { item: SelectionEvidenceItem }) {
  const link = recordLink(item);
  return (
    <div className="p-3 bg-muted rounded-lg space-y-1">
      <div className="flex flex-wrap items-center gap-2">
        <Badge variant="outline">{KIND_LABELS[item.kind]}</Badge>
        {link ? (
          <Link to={link} className="font-mono font-medium text-sm text-primary hover:underline">
            {item.code}
          </Link>
        ) : (
          <span className="font-mono font-medium text-sm">{item.code}</span>
        )}
        {item.name && <span className="text-sm text-muted-foreground truncate">{item.name}</span>}
        {item.unresolved && <Badge variant="secondary">cited opaque — did not resolve</Badge>}
      </div>
      {item.kind === 'verdict' && (
        <div className="flex flex-wrap gap-2 text-sm items-center">
          {item.decision && <Badge className={DECISION_STYLES[item.decision] ?? ''}>{item.decision}</Badge>}
          {item.subjectRef && <span className="text-xs">subject <span className="font-mono">{item.subjectRef.slice(0, 8)}…</span></span>}
          {item.trialRef && <span className="text-xs">trial <span className="font-mono">{item.trialRef.slice(0, 8)}…</span></span>}
        </div>
      )}
      {item.kind === 'verdict' && item.notes && (
        <p className="text-sm italic">“{item.notes}”</p>
      )}
      {item.kind === 'cross' && (
        <p className="text-xs text-muted-foreground">
          parents <span className="font-mono">{item.femaleParent?.slice(0, 8)}…</span> × <span className="font-mono">{item.maleParent?.slice(0, 8)}…</span>
        </p>
      )}
      {item.kind === 'accession' && item.genus && (
        <p className="text-xs italic">{item.genus} {item.species}</p>
      )}
      {item.kind === 'observation' && (
        <div className="flex flex-wrap gap-2 text-sm">
          {item.value !== undefined && <Badge variant="secondary" className="font-mono">{item.value}</Badge>}
          {item.observedAt && <span className="font-mono text-xs text-muted-foreground">{item.observedAt}</span>}
          {item.unitCode && <span className="text-xs">unit <span className="font-mono">{item.unitCode}</span></span>}
          {item.variableCode && (
            <span className="text-xs">variable <span className="font-mono">{item.variableCode}</span>
              {item.variableName && <> — {item.variableName}</>}
              {item.variableStatus && <Badge variant="outline" className="ml-1">{item.variableStatus}</Badge>}
            </span>
          )}
          {!item.variableCode && item.variableRef && (
            <span className="text-xs text-amber-600">variable <span className="font-mono">{item.variableRef.slice(0, 8)}…</span> cited opaque — did not resolve</span>
          )}
        </div>
      )}
      <div className="text-xs text-muted-foreground space-y-0.5">
        <p>source <span className="font-mono">{item.sourceCellType}</span> · schema <span className="font-mono">{item.sourceSchema}</span></p>
        <p className="font-mono truncate" title={item.sourceEndpoint}>{item.sourceEndpoint}</p>
        <p>digest <span className="font-mono" title={item.responseDigest}>{item.responseDigest.slice(0, 16)}…</span> · record <span className="font-mono" title={item.publicId}>{item.publicId.slice(0, 8)}…</span> <CopyButton value={item.publicId} label={`${item.kind} record ID`} /></p>
      </div>
    </div>
  );
}

export function SelectionEvidence() {
  // Navigation context (e.g. /reevu/selection-evidence?verdict=<code> from a
  // verdict page) seeds the code ONCE and auto-asks ONCE via the ref guard
  // below. Afterwards the field is fully user-owned: edits never re-trigger,
  // and resubmits use the edited value (explicit input wins).
  const [searchParams] = useSearchParams();
  const [navParams] = useState(() => new URLSearchParams(searchParams.toString()));
  const [verdictCode, setVerdictCode] = useState(() => readNavParam(navParams, 'verdict'));
  const [answer, setAnswer] = useState<SelectionAnswer | null>(null);
  const [requestId, setRequestId] = useState<string | null>(null);
  const autoAsked = useRef(false);

  const mutation = useMutation({
    mutationFn: async (code: string) => {
      const { answer: raw, requestId: rid } = await askReevu(`What evidence bears on selection verdict ${code}?`);
      if (!isSelectionAnswer(raw)) {
        throw new Error('Unexpected answer shape: expected a selection-evidence answer.');
      }
      return { answer: raw as SelectionAnswer, requestId: rid };
    },
    retry: (count, err) => isRetryableReevuError(err) && count < 2,
    onSuccess: ({ answer: next, requestId: rid }) => {
      setAnswer(next);
      setRequestId(rid);
    },
  });

  // Auto-ask exactly once for navigation-carried codes. The ref guard (not
  // the code value) controls firing, so later user edits never re-trigger
  // and resubmits always use the edited field value.
  const askOnce = (code: string) => {
    if (!autoAsked.current && code.trim()) {
      autoAsked.current = true;
      mutation.mutate(code.trim());
    }
  };
  useEffect(() => {
    askOnce(readNavParam(navParams, 'verdict'));
    // Mount-once by design: navigation context seeds, user input rules after.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const errorDetail = (err: unknown) => {
    if (err instanceof ReevuApiError) {
      switch (err.code) {
        case 'invalid_input': return 'Use an exact verdict code (1..128 chars, A–Z a–z 0–9 . _ - :). Other questions are denied, never guessed.';
        case 'tenant_scope': return 'Verdict or evidence outside your tenant scope cannot be composed (403).';
        case 'unauthorized': return '401 — missing/invalid OIDC bearer or dev headers.';
        case 'rate_limited': return '429 — identity answer budget exhausted.';
        case 'storage_unavailable': return '503 — upstream evidence unreadable; the path failed closed rather than guessing.';
        default: return formatReevuApiError(err);
      }
    }
    return err instanceof Error ? err.message : 'Failed to retrieve.';
  };

  const evidence: SelectionEvidenceItem[] = answer?.evidence ?? [];
  const countKind = (kind: SelectionEvidenceItem['kind']) => evidence.filter((e) => e.kind === kind).length;

  return (
    <div className="max-w-4xl mx-auto space-y-6 animate-fade-in">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-2xl lg:text-3xl font-bold">Selection Evidence</h1>
          <p className="text-muted-foreground mt-1">Why was this verdict made — composed evidence, owned by no one here</p>
        </div>
        <Button variant="outline" asChild><Link to="/selections">← Verdicts</Link></Button>
      </div>

      <Card>
        <CardHeader>
          <CardTitle>Ask by verdict code</CardTitle>
          <CardDescription>One deterministic shape: verdict → subject → trial → observations → variables. Bounded fan-out 6+U+V, first pages only. The answer is an ephemeral derivation; source records remain durable and the answer can be asked again after retrieval restart.</CardDescription>
        </CardHeader>
        <CardContent className="space-y-4">
          <form
            className="flex flex-col sm:flex-row gap-3"
            onSubmit={(e) => {
              e.preventDefault();
              if (verdictCode.trim()) {
                setAnswer(null);
                setRequestId(null);
                mutation.mutate(verdictCode.trim());
              }
            }}
          >
            <div className="flex-1 space-y-2">
              <Label htmlFor="verdict-code">Verdict code *</Label>
              <Input
                id="verdict-code"
                value={verdictCode}
                onChange={(e) => setVerdictCode(e.target.value)}
                placeholder="SEL-2024-001"
                className="font-mono"
                aria-label="Verdict code"
              />
              {readNavParam(navParams, 'verdict') && (
                <p className="text-xs text-emerald-600">Carried from navigation — edit freely; your input always wins over carried context.</p>
              )}
            </div>
            <div className="flex items-end">
              <Button type="submit" disabled={!verdictCode.trim() || mutation.isPending}>
                {mutation.isPending ? 'Retrieving...' : 'Show Evidence'}
              </Button>
            </div>
          </form>

          {mutation.isPending && (
            <div className="space-y-2" aria-live="polite">
              <Skeleton className="h-12 w-full" />
              <Skeleton className="h-12 w-full" />
              <p className="text-sm text-muted-foreground animate-pulse">Loading — composing verdict, subject, trial, observation, and variable evidence...</p>
            </div>
          )}

          {mutation.isError && (
            <div className="rounded-lg border border-red-200 bg-red-50 p-4 text-red-900 dark:border-red-900/40 dark:bg-red-950/40 dark:text-red-100" role="alert">
              <p className="font-medium">{errorDetail(mutation.error)}</p>
              {mutation.error instanceof ReevuApiError && (
                <div className="mt-2 flex flex-wrap gap-2">
                  <Badge variant="outline">code: {(mutation.error as ReevuApiError).code}</Badge>
                  <Badge variant="outline">status: {(mutation.error as ReevuApiError).status}</Badge>
                  {(mutation.error as ReevuApiError).requestId && (
                    <Badge variant="outline">x-request-id: {(mutation.error as ReevuApiError).requestId}</Badge>
                  )}
                </div>
              )}
            </div>
          )}

          {!mutation.isPending && !mutation.isError && answer === null && (
            <div className="rounded-lg border border-dashed p-4 text-center text-sm text-muted-foreground">
              Empty — enter an exact verdict code. Unknown codes return an explicit zero-answer, never a fabricated pack.
            </div>
          )}

          {answer && (
            <div className="rounded-lg border border-emerald-200 bg-emerald-50/50 p-4 dark:border-emerald-900/40 dark:bg-emerald-950/20" role="status">
              <p className="font-medium">{answer.answer}</p>
              <div className="mt-2 flex flex-wrap gap-2 text-xs">
                <Badge variant="outline">schema {answer.meta.schemaVersion}</Badge>
                <Badge variant="outline">query {answer.meta.queryDigest.slice(0, 16)}…</Badge>
                <Badge variant="outline">{answer.meta.producerInstance}</Badge>
                {requestId && <Badge variant="outline">x-request-id {requestId}</Badge>}
                <Badge variant="secondary">{answer.verdictCode}</Badge>
              </div>
            </div>
          )}
        </CardContent>
      </Card>

      {answer && (
        <Card>
          <CardHeader>
            <CardTitle>
              Evidence — {countKind('study')} {countKind('study') === 1 ? 'study' : 'studies'}, {countKind('observation')} {countKind('observation') === 1 ? 'observation' : 'observations'}, {countKind('variable')} {countKind('variable') === 1 ? 'variable' : 'variables'}
            </CardTitle>
            <CardDescription>Verdict first, then subject, parent accessions, trial, studies, observations, variables. Retrieval derives this pack; the records stay owned upstream.</CardDescription>
          </CardHeader>
          <CardContent className="space-y-3">
            {evidence.length === 0 ? (
              <p className="text-sm text-muted-foreground text-center py-4">No evidence — the zero-answer above is digest-bound to the reads performed.</p>
            ) : (
              evidence.map((item) => <EvidenceRow key={item.evidenceId} item={item} />)
            )}
          </CardContent>
        </Card>
      )}

      <Card><CardContent className="p-4 text-xs text-muted-foreground">States: loading (skeleton + pulse), empty (pre-ask note), error with explicit 422/401/403/429/503 codes + denial echo + correlation id, success with digest badges. Values render byte-identical and are never parsed here. Unresolved references render as opaque citations with the limitation in the answer text — absence is represented honestly, never converted into failure. Full answers: <span className="font-mono">meta.queryDigest</span> binds question, identity, verdict code, and evidence digests in read order.</CardContent></Card>
    </div>
  );
}
