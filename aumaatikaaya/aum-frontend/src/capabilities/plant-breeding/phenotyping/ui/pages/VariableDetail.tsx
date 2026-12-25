/**
 * Variable Detail — single ontology variable read.
 * Frozen contract: `cell-shard-backend/boundary-ontology/openapi/ontology-v1.json`
 * (`GET /api/v2/ontology/variables/{publicId}`). This page speaks only the
 * ontology boundary. Component refs (trait/method/scale) render verbatim
 * with exact-byte copy — the page resolves nothing; ontology stays the sole
 * variable authority. Existence target for observation `variableRef` links.
 */
import { Link, useParams } from 'react-router-dom';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Badge } from '@/components/ui/badge';
import { Skeleton } from '@/components/ui/skeleton';
import { CopyButton } from '@/components/ui/copy-button';
import { RefreshCw } from 'lucide-react';
import {
  OntologyApiError,
  formatOntologyApiError,
  getOntologyVariable,
} from '@/capabilities/plant-breeding/phenotyping/data/ontologyVariables';

function Field({ label, mono, children }: { label: string; mono?: boolean; children: React.ReactNode }) {
  return (
    <div>
      <dt className="text-xs font-medium text-muted-foreground uppercase">{label}</dt>
      <dd className={`mt-1 text-sm ${mono ? 'font-mono' : ''}`}>{children}</dd>
    </div>
  );
}

export function VariableDetail() {
  const { id: publicId } = useParams<{ id: string }>();
  const queryClient = useQueryClient();

  const { data: variable, isLoading, error } = useQuery({
    queryKey: ['ontology-variable', publicId],
    queryFn: () => getOntologyVariable(publicId!),
    enabled: !!publicId,
  });

  const apiError = error instanceof OntologyApiError ? error : null;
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

  if (error || !variable) {
    return (
      <div className="max-w-4xl mx-auto">
        <Card>
          <CardContent className="p-12 text-center space-y-3">
            <div className="text-6xl mb-4">📏</div>
            <h2 className="text-2xl font-bold">
              {isNotFound ? 'Variable Not Found' : isBadId ? 'Invalid Variable Reference' : 'Error Loading Variable'}
            </h2>
            <p className="text-muted-foreground">
              {isNotFound
                ? 'No variable with that public id exists for this tenant.'
                : isBadId
                  ? 'The reference is not a valid UUIDv7 public id. Detail links carry the cell-issued publicId.'
                  : formatOntologyApiError(error)}
            </p>
            <div className="flex gap-3 justify-center">
              <Button asChild><Link to="/variables">← Back to Variables</Link></Button>
              {!isNotFound && !isBadId && (
                <Button variant="outline" onClick={() => queryClient.invalidateQueries({ queryKey: ['ontology-variable', publicId] })}>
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
          <Button variant="ghost" size="icon" asChild aria-label="Back to variables">
            <Link to="/variables">←</Link>
          </Button>
          <div>
            <h1 className="text-2xl lg:text-3xl font-bold font-mono">{variable.code}</h1>
            <div className="flex flex-wrap gap-2 mt-1">
              <Badge variant="secondary">{variable.name}</Badge>
              <Badge variant="outline">{variable.status}</Badge>
              {variable.replayed && <Badge variant="secondary">replayed</Badge>}
            </div>
          </div>
        </div>
      </div>

      <Card>
        <CardHeader><CardTitle>Authoritative Identity</CardTitle></CardHeader>
        <CardContent>
          <dl className="grid grid-cols-1 md:grid-cols-2 gap-4">
            <Field label="Code (curator-assigned, unique per tenant)" mono>{variable.code}</Field>
            <Field label="Public ID (cell-issued UUIDv7)" mono>
              <span className="inline-flex items-center gap-1">
                <span className="bg-muted px-2 py-1 rounded break-all">{variable.publicId}</span>
                <CopyButton value={variable.publicId} label="variable public ID" />
              </span>
            </Field>
            {variable.growthStage && <Field label="Growth Stage">{variable.growthStage}</Field>}
          </dl>
        </CardContent>
      </Card>

      <Card>
        <CardHeader><CardTitle>Components (opaque)</CardTitle></CardHeader>
        <CardContent>
          <dl className="space-y-4">
            {(
              [
                ['Trait Ref', variable.traitId, 'trait UUID'],
                ['Method Ref', variable.methodId, 'method UUID'],
                ['Scale Ref', variable.scaleId, 'scale UUID'],
              ] as const
            ).map(([label, value, copyLabel]) => (
              <Field key={label} label={label} mono>
                <span className="inline-flex items-center gap-1">
                  <span className="bg-muted px-2 py-1 rounded break-all">{value}</span>
                  <CopyButton value={value} label={copyLabel} />
                </span>
              </Field>
            ))}
          </dl>
          <p className="mt-3 text-xs text-muted-foreground">
            Component identities live in the ontology cell and are cited here verbatim — never resolved. The variable is the trait × method × scale composition; observations cite this variable's publicId opaquely.
          </p>
        </CardContent>
      </Card>

      <Card><CardContent className="p-4 text-xs text-muted-foreground">Read through `GET /api/v2/ontology/variables/{'{publicId}'}` with tenant-gated admission. Provenance: one atomic commit at registration; this view derives nothing and owns nothing.</CardContent></Card>
    </div>
  );
}
