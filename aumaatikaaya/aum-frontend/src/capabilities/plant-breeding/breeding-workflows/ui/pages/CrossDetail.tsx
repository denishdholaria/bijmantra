/**
 * Cross Detail — authoritative cross read.
 * Frozen contract: `cell-shard-backend/boundary-breeding/openapi/breeding-v1.json`.
 * Reads one cross by publicId through `GET /api/v2/breeding/crosses/{publicId}`
 * (the route parameter keeps its legacy `:id` name; its runtime value is the
 * UUIDv7 publicId). No update, no delete, no progeny fetching, no pedigree or
 * trials tabs: those live in other cells or later slices, or not at all.
 * Parents render verbatim and opaque, never resolved.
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
  BreedingApiError,
  formatBreedingApiError,
  getBreedingCross,
} from '@/capabilities/plant-breeding/breeding-workflows/data/breedingCrosses';

function Field({ label, children, mono }: { label: string; children: React.ReactNode; mono?: boolean }) {
  return (
    <div>
      <dt className="text-sm font-semibold text-muted-foreground">{label}</dt>
      <dd className={`mt-1 ${mono ? 'font-mono text-sm break-all' : ''}`}>{children}</dd>
    </div>
  );
}

export function CrossDetail() {
  // Legacy parameter name preserved; value is the UUIDv7 publicId.
  const { id: publicId } = useParams<{ id: string }>();
  const queryClient = useQueryClient();

  const { data: cross, isLoading, error } = useQuery({
    queryKey: ['breeding-cross', publicId],
    queryFn: () => getBreedingCross(publicId!),
    enabled: !!publicId,
  });

  const apiError = error instanceof BreedingApiError ? error : null;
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

  if (error || !cross) {
    return (
      <div className="max-w-4xl mx-auto">
        <Card>
          <CardContent className="p-12 text-center space-y-3">
            <div className="text-6xl mb-4">🧬</div>
            <h2 className="text-2xl font-bold">
              {isNotFound ? 'Cross Not Found' : isBadId ? 'Invalid Cross Reference' : 'Error Loading Cross'}
            </h2>
            <p className="text-muted-foreground">
              {isNotFound
                ? 'No cross with that public id exists for this tenant.'
                : isBadId
                  ? 'The reference is not a valid UUIDv7 public id. Detail links carry the cell-issued publicId.'
                  : formatBreedingApiError(error)}
            </p>
            {apiError && (
              <div className="flex flex-wrap gap-2 justify-center">
                <Badge variant="outline">code: {apiError.code}</Badge>
                <Badge variant="outline">status: {apiError.status}</Badge>
              </div>
            )}
            <div className="flex gap-3 justify-center">
              <Button asChild><Link to="/crosses">← Back to Crosses</Link></Button>
              {!isNotFound && !isBadId && (
                <Button variant="outline" onClick={() => queryClient.invalidateQueries({ queryKey: ['breeding-cross', publicId] })}>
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
          <Button variant="ghost" size="icon" asChild aria-label="Back to crosses">
            <Link to="/crosses">←</Link>
          </Button>
          <div>
            <h1 className="text-2xl lg:text-3xl font-bold font-mono">{cross.code}</h1>
            <div className="flex flex-wrap gap-2 mt-1">
              <Badge variant="secondary">{cross.name}</Badge>
              {cross.crossType && <Badge variant="outline">{cross.crossType}</Badge>}
              {cross.replayed && <Badge variant="secondary">replayed</Badge>}
            </div>
          </div>
        </div>
        <div className="flex flex-wrap gap-2">
          <Button variant="outline" asChild>
            <Link to={`/selections?subjectRef=${encodeURIComponent(cross.publicId)}`}>View Verdicts</Link>
          </Button>
          <Button asChild>
            <Link to={`/selections/new?subject=${encodeURIComponent(cross.publicId)}`}>Record Verdict</Link>
          </Button>
        </div>
      </div>

      <Card>
        <CardHeader><CardTitle>Authoritative Identity</CardTitle></CardHeader>
        <CardContent>
          <dl className="grid grid-cols-1 md:grid-cols-2 gap-4">
            <Field label="Code (curator-assigned, unique per tenant)" mono>{cross.code}</Field>
            <Field label="Public ID (cell-issued UUIDv7)" mono>
              <span className="inline-flex items-center gap-1">
                <span className="bg-muted px-2 py-1 rounded">{cross.publicId}</span>
                <CopyButton value={cross.publicId} label="cross public ID" />
              </span>
            </Field>
          </dl>
          <p className="mt-3 text-xs text-muted-foreground">
            The code is the breeding identity (never overwritten); the publicId is the platform identity cited opaquely elsewhere. Neither is a legacy database id.
          </p>
        </CardContent>
      </Card>

      <div className="grid grid-cols-1 lg:grid-cols-2 gap-6">
        <Card>
          <CardHeader><CardTitle>Parents (opaque)</CardTitle></CardHeader>
          <CardContent>
            <dl className="space-y-4">
              <Field label="Female Parent ♀" mono>
                <span className="inline-flex items-center gap-1">
                  {cross.femaleParent}
                  <CopyButton value={cross.femaleParent} label="female parent UUID" />
                </span>
              </Field>
              <Field label="Male Parent ♂" mono>
                <span className="inline-flex items-center gap-1">
                  {cross.maleParent}
                  <CopyButton value={cross.maleParent} label="male parent UUID" />
                </span>
              </Field>
            </dl>
            <p className="mt-3 text-xs text-muted-foreground">
              Stored exactly as supplied — shape-checked UUIDs, never resolved against germplasm. A well-formed but nonexistent parent is accepted by design; no existence check happens in the write path.
            </p>
          </CardContent>
        </Card>

        <Card>
          <CardHeader><CardTitle>Project & Classification</CardTitle></CardHeader>
          <CardContent>
            <dl className="space-y-4">
              <Field label="Project Ref (existence-gated in-tenant)" mono>{cross.projectRef}</Field>
              <Field label="Planned Cross Ref (optional opaque link)" mono>{cross.plannedCrossRef ?? '-'}</Field>
              <Field label="Generation">{cross.generation ?? '-'}</Field>
            </dl>
            <p className="mt-3 text-xs text-muted-foreground">
              The project had to exist in this tenant at registration; the planned-cross link, when present, did too. Execution is evidenced by this record naming the plan — the registry has no status transitions.
            </p>
          </CardContent>
        </Card>
      </div>

      <Card><CardContent className="p-4 text-xs text-muted-foreground">Read through `GET /api/v2/breeding/crosses/{'{publicId}'}` with tenant-gated admission. Provenance: one atomic commit (cross + local-first audit) at registration; this view derives nothing and owns nothing. Progeny, pedigree graphs, trials, inventory, and selection math are separate concerns and intentionally absent here.</CardContent></Card>
    </div>
  );
}
