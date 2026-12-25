/**
 * Selection Verdict Detail — authoritative verdict read.
 * Frozen contract: `cell-shard-backend/boundary-breeding/openapi/breeding-v1.json`.
 * Reads one verdict by publicId through `GET /api/v2/breeding/selections/{publicId}`.
 * No update, no delete, no recommendation math: the subject and trial render
 * verbatim and opaque, never resolved. Notes render as the human rationale
 * they are — not as machine evidence.
 */
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Link, useParams } from 'react-router-dom';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Badge } from '@/components/ui/badge';
import { CopyButton } from '@/components/ui/copy-button';
import { Skeleton } from '@/components/ui/skeleton';
import { RefreshCw } from 'lucide-react';
import {
  SelectionApiError,
  formatSelectionApiError,
  getSelectionVerdict,
} from '@/capabilities/plant-breeding/breeding-workflows/data/selectionVerdicts';

const DECISION_STYLES: Record<string, string> = {
  advance: 'bg-emerald-600 text-white',
  reject: 'bg-red-600 text-white',
  hold: 'bg-amber-500 text-white',
  release: 'bg-blue-600 text-white',
};

const DECISION_LABELS: Record<string, string> = {
  advance: 'Advance — selected forward',
  reject: 'Reject — selected out',
  hold: 'Hold — deferred decision',
  release: 'Release — approved for release',
};

function Field({ label, children, mono }: { label: string; children: React.ReactNode; mono?: boolean }) {
  return (
    <div>
      <dt className="text-sm font-semibold text-muted-foreground">{label}</dt>
      <dd className={`mt-1 ${mono ? 'font-mono text-sm break-all' : ''}`}>{children}</dd>
    </div>
  );
}

export function SelectionDetail() {
  const { id: publicId } = useParams<{ id: string }>();
  const queryClient = useQueryClient();

  const { data: verdict, isLoading, error } = useQuery({
    queryKey: ['selection-verdict', publicId],
    queryFn: () => getSelectionVerdict(publicId!),
    enabled: !!publicId,
  });

  const apiError = error instanceof SelectionApiError ? error : null;
  const isNotFound = apiError?.code === 'not_found';
  const isBadId = apiError?.code === 'invalid_input';

  if (isLoading) {
    return (
      <div className="max-w-5xl mx-auto space-y-6">
        <Skeleton className="h-20 w-full" />
        <Skeleton className="h-64 w-full" />
      </div>
    );
  }

  if (error || !verdict) {
    return (
      <div className="max-w-4xl mx-auto">
        <Card>
          <CardContent className="p-12 text-center space-y-3">
            <div className="text-6xl mb-4">⚖️</div>
            <h2 className="text-2xl font-bold">
              {isNotFound ? 'Verdict Not Found' : isBadId ? 'Invalid Verdict Reference' : 'Error Loading Verdict'}
            </h2>
            <p className="text-muted-foreground">
              {isNotFound
                ? 'No verdict with that public id exists for this tenant.'
                : isBadId
                  ? 'The reference is not a valid UUIDv7 public id. Detail links carry the cell-issued publicId.'
                  : formatSelectionApiError(error)}
            </p>
            {apiError && (
              <div className="flex flex-wrap gap-2 justify-center">
                <Badge variant="outline">code: {apiError.code}</Badge>
                <Badge variant="outline">status: {apiError.status}</Badge>
              </div>
            )}
            <div className="flex gap-3 justify-center">
              <Button asChild><Link to="/selections">← Back to Verdicts</Link></Button>
              {!isNotFound && !isBadId && (
                <Button variant="outline" onClick={() => queryClient.invalidateQueries({ queryKey: ['selection-verdict', publicId] })}>
                  <RefreshCw className="h-4 w-4 mr-2" /> Retry
                </Button>
              )}
            </div>
          </CardContent>
        </Card>
      </div>
    );
  }

  return (
    <div className="max-w-5xl mx-auto space-y-6 animate-fade-in">
      <div className="flex items-center justify-between gap-4">
        <div className="flex items-center gap-4">
          <Button variant="ghost" size="icon" asChild aria-label="Back to verdicts">
            <Link to="/selections">←</Link>
          </Button>
          <div>
            <h1 className="text-2xl lg:text-3xl font-bold font-mono">{verdict.code}</h1>
            <div className="flex flex-wrap gap-2 mt-1">
              <Badge className={DECISION_STYLES[verdict.decision] ?? ''}>{verdict.decision}</Badge>
              <span className="text-sm text-muted-foreground">{verdict.name}</span>
              {verdict.replayed && <Badge variant="secondary">replayed</Badge>}
            </div>
          </div>
        </div>
        <div className="flex flex-wrap gap-2">
          <Button variant="outline" asChild>
            <Link to={`/selections?subjectRef=${encodeURIComponent(verdict.subjectRef)}`}>Related Verdicts</Link>
          </Button>
          <Button asChild>
            <Link to={`/reevu/selection-evidence?verdict=${encodeURIComponent(verdict.code)}`}>View Evidence</Link>
          </Button>
        </div>
      </div>

      <Card>
        <CardHeader><CardTitle>Verdict</CardTitle></CardHeader>
        <CardContent>
          <dl className="grid grid-cols-1 md:grid-cols-2 gap-4">
            <Field label="Decision">{DECISION_LABELS[verdict.decision] ?? verdict.decision}</Field>
            <Field label="Name">{verdict.name}</Field>
            <Field label="Public ID (cell-issued UUIDv7)" mono>
              <span className="inline-flex items-center gap-1">
                <span className="bg-muted px-2 py-1 rounded">{verdict.publicId}</span>
                <CopyButton value={verdict.publicId} label="verdict public ID" />
              </span>
            </Field>
            <Field label="Code (curator-assigned, unique per tenant)" mono>{verdict.code}</Field>
          </dl>
        </CardContent>
      </Card>

      <div className="grid grid-cols-1 lg:grid-cols-2 gap-6">
        <Card>
          <CardHeader><CardTitle>Subject (opaque)</CardTitle></CardHeader>
          <CardContent>
            <Field label="Subject Ref" mono>
              <span className="inline-flex items-center gap-1">
                {verdict.subjectRef}
                <CopyButton value={verdict.subjectRef} label="subject reference" />
              </span>
            </Field>
            <p className="mt-3 text-xs text-muted-foreground">
              Stored exactly as supplied — shape-checked UUID, never resolved against crosses, accessions, or anything else. A well-formed but nonexistent subject is accepted by design.
            </p>
          </CardContent>
        </Card>

        <Card>
          <CardHeader><CardTitle>Trial Context (opaque, optional)</CardTitle></CardHeader>
          <CardContent>
            <Field label="Trial Ref" mono>
              {verdict.trialRef ? (
                <span className="inline-flex items-center gap-1">
                  {verdict.trialRef}
                  <CopyButton value={verdict.trialRef} label="trial reference" />
                </span>
              ) : '-'}
            </Field>
            <p className="mt-3 text-xs text-muted-foreground">
              Optional opaque context, stored verbatim. Not an evidence join, not trial ownership.
            </p>
          </CardContent>
        </Card>
      </div>

      <Card>
        <CardHeader><CardTitle>Breeder Notes</CardTitle></CardHeader>
        <CardContent>
          {verdict.notes ? (
            <p className="text-sm whitespace-pre-wrap">{verdict.notes}</p>
          ) : (
            <p className="text-muted-foreground text-center py-4">No notes recorded — rationale lives here when the breeder writes it.</p>
          )}
          <p className="mt-3 text-xs text-muted-foreground">Human rationale only. Machine references belong in ruled fields or not at all.</p>
        </CardContent>
      </Card>

      <Card><CardContent className="p-4 text-xs text-muted-foreground">Read through `GET /api/v2/breeding/selections/{'{publicId}'}` with tenant-gated admission. Provenance: one atomic commit (verdict + local-first audit) at registration; this view derives nothing and owns nothing. Scores, models, evidence packs, and explanations are separate concerns and intentionally absent here.</CardContent></Card>
    </div>
  );
}
