/**
 * Trial Observation Lookup — composed REEVU retrieval over frozen contracts.
 *
 * Asks one deterministic question shape ("What observations were recorded
 * for trial <code>?") through the retrieval boundary, which composes trial,
 * phenotype, and ontology records via their declared REST contracts. Every
 * fact renders with its provenance trail (source cell, endpoint, schema,
 * response digest). This page never guesses: unknown trials yield an
 * explicit zero-answer, unparseable questions are 422 upstream.
 *
 * Deliberately outside the ReevuChat workbench runtime: one question shape,
 * one answer, no chat system.
 */
import { useState } from 'react';
import { useMutation } from '@tanstack/react-query';
import { Link } from 'react-router-dom';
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
  isCompositionAnswer,
  isRetryableReevuError,
  type CompositionAnswer,
  type CompositionEvidenceItem,
  type ReevuAnswer,
} from '@/capabilities/ai/data/reevuAnswers';

/**
 * Deep link for an evidence item. Direct detail routes do not exist for
 * trial-family records (G2), so trial items use the trialCode-filtered study
 * list and study/observation/variable items use literal code search — all
 * documented list/filter fallbacks, never invented detail pages.
 */
function recordLink(item: CompositionEvidenceItem): string | null {
  switch (item.kind) {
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

function EvidenceRow({ item }: { item: CompositionEvidenceItem }) {
  const link = recordLink(item);
  return (
    <div className="p-3 bg-muted rounded-lg space-y-1">
      <div className="flex flex-wrap items-center gap-2">
        <Badge variant="outline">{item.kind}</Badge>
        {link ? (
          <Link to={link} className="font-mono font-medium text-sm text-primary hover:underline">
            {item.code}
          </Link>
        ) : (
          <span className="font-mono font-medium text-sm">{item.code}</span>
        )}
        {item.name && <span className="text-sm text-muted-foreground truncate">{item.name}</span>}
      </div>
      {item.kind === 'observation' && (
        <div className="flex flex-wrap gap-2 text-sm">
          <Badge variant="secondary" className="font-mono">{item.value}</Badge>
          {item.observedAt && <span className="font-mono text-xs text-muted-foreground">{item.observedAt}</span>}
          {item.unitCode && <span className="text-xs">unit <span className="font-mono">{item.unitCode}</span></span>}
          {item.variableCode && (
            <span className="text-xs">variable <span className="font-mono">{item.variableCode}</span>
              {item.variableName && <> — {item.variableName}</>}
              {item.variableStatus && <Badge variant="outline" className="ml-1">{item.variableStatus}</Badge>}
            </span>
          )}
        </div>
      )}
      {item.kind === 'study' && item.trialCode && (
        <p className="text-xs text-muted-foreground">study of trial <span className="font-mono">{item.trialCode}</span></p>
      )}
      <div className="text-xs text-muted-foreground space-y-0.5">
        <p>source <span className="font-mono">{item.sourceCellType}</span> · schema <span className="font-mono">{item.sourceSchema}</span></p>
        <p className="font-mono truncate" title={item.sourceEndpoint}>{item.sourceEndpoint}</p>
        <p>digest <span className="font-mono" title={item.responseDigest}>{item.responseDigest.slice(0, 16)}…</span> · record <span className="font-mono" title={item.publicId}>{item.publicId.slice(0, 8)}…</span> <CopyButton value={item.publicId} label={`${item.kind} record ID`} /></p>
      </div>
    </div>
  );
}

export function TrialObservationLookup() {
  const [trialCode, setTrialCode] = useState('');
  const [answer, setAnswer] = useState<CompositionAnswer | null>(null);
  const [requestId, setRequestId] = useState<string | null>(null);

  const mutation = useMutation({
    mutationFn: async (code: string) => {
      const { answer: raw, requestId: rid } = await askReevu(`What observations were recorded for trial ${code}?`);
      if (!isCompositionAnswer(raw)) {
        throw new Error('Unexpected answer shape: expected a composed trial/observation answer.');
      }
      return { answer: raw as CompositionAnswer, requestId: rid };
    },
    retry: (count, err) => isRetryableReevuError(err) && count < 2,
    onSuccess: ({ answer: next, requestId: rid }) => {
      setAnswer(next);
      setRequestId(rid);
    },
  });

  const errorDetail = (err: unknown) => {
    if (err instanceof ReevuApiError) {
      switch (err.code) {
        case 'invalid_input':
          return 'Use an exact trial code (1..128 chars, A–Z a–z 0–9 . _ - :). Other questions are denied, never guessed.';
        case 'tenant_scope': return 'Trial records outside your tenant scope cannot be composed (403).';
        case 'unauthorized': return '401 — missing/invalid OIDC bearer or dev headers.';
        case 'rate_limited': return '429 — identity answer budget exhausted.';
        case 'storage_unavailable': return '503 — upstream evidence unreadable; the path failed closed rather than guessing.';
        default: return formatReevuApiError(err);
      }
    }
    return err instanceof Error ? err.message : 'Failed to retrieve.';
  };

  const evidence: CompositionEvidenceItem[] = answer?.evidence ?? [];
  const byKind = (kind: CompositionEvidenceItem['kind']) => evidence.filter((e) => e.kind === kind);

  return (
    <div className="max-w-4xl mx-auto space-y-6 animate-fade-in">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-2xl lg:text-3xl font-bold">Trial Observations</h1>
          <p className="text-muted-foreground mt-1">Composed retrieval — trial + phenotype + ontology, every fact with provenance</p>
        </div>
        <Button variant="outline" asChild><Link to="/reevu">← REEVU</Link></Button>
      </div>

      <Card>
        <CardHeader>
          <CardTitle>Ask by trial code</CardTitle>
          <CardDescription>One deterministic shape: observations bound to the trial's studies, units matched in-tenant, variable context resolved. Bounded fan-out 1+1+1+U+V, first pages only.</CardDescription>
        </CardHeader>
        <CardContent className="space-y-4">
          <form
            className="flex flex-col sm:flex-row gap-3"
            onSubmit={(e) => {
              e.preventDefault();
              if (trialCode.trim()) {
                setAnswer(null);
                setRequestId(null);
                mutation.mutate(trialCode.trim());
              }
            }}
          >
            <div className="flex-1 space-y-2">
              <Label htmlFor="trial-code">Trial code *</Label>
              <Input
                id="trial-code"
                value={trialCode}
                onChange={(e) => setTrialCode(e.target.value)}
                placeholder="T24"
                className="font-mono"
                aria-label="Trial code"
              />
            </div>
            <div className="flex items-end">
              <Button type="submit" disabled={!trialCode.trim() || mutation.isPending}>
                {mutation.isPending ? 'Retrieving...' : 'Retrieve'}
              </Button>
            </div>
          </form>

          {mutation.isPending && (
            <div className="space-y-2" aria-live="polite">
              <Skeleton className="h-12 w-full" />
              <Skeleton className="h-12 w-full" />
              <p className="text-sm text-muted-foreground animate-pulse">Loading — composing trial, phenotype, and ontology evidence...</p>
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
              Empty — enter an exact trial code. Unknown codes return an explicit zero-answer, never a fabricated one.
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
                <Badge variant="secondary">{answer.trialCode}</Badge>
              </div>
            </div>
          )}
        </CardContent>
      </Card>

      {answer && (
        <Card>
          <CardHeader>
            <CardTitle>
              Evidence — {byKind('study').length} {byKind('study').length === 1 ? 'study' : 'studies'}, {byKind('observation').length} {byKind('observation').length === 1 ? 'observation' : 'observations'}, {byKind('variable').length} {byKind('variable').length === 1 ? 'variable' : 'variables'}
            </CardTitle>
            <CardDescription>Trial record first, then studies, observations grouped by unit, then variables. Retrieval derives this pack; the records stay owned upstream.</CardDescription>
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

      <Card><CardContent className="p-4 text-xs text-muted-foreground">States: loading (skeleton + pulse), empty (pre-ask note), error with explicit 422/401/403/429/503 codes + denial echo + correlation id, success with replayable-style digest badges. Values render byte-identical and are never parsed here. Full answers: <span className="font-mono">meta.queryDigest</span> binds question, identity, trial code, and evidence digests in read order.</CardContent></Card>
    </div>
  );
}
