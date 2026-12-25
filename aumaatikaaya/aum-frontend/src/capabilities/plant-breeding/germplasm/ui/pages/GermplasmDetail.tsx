/**
 * Germplasm Detail — authoritative passport read.
 * Frozen contract: `cell-shard-backend/boundary-germplasm/openapi/germplasm-v1.json`.
 * Reads one accession by publicId through `GET /api/v2/germplasm/accessions/{publicId}`
 * (the route parameter keeps its legacy `:germplasmDbId` name; its runtime
 * value is the UUIDv7 publicId). No update, no delete, no cross-domain
 * joins: trials, observations, inventory, images, and pedigree analysis live
 * in their own cells and are out of scope here. Pedigree refs render verbatim
 * and opaque, never resolved.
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
  BIOLOGICAL_STATUSES,
  STORAGE_TYPES,
  GermplasmApiError,
  formatGermplasmApiError,
  getGermplasmAccession,
} from '@/capabilities/plant-breeding/germplasm/data/germplasmAccessions';

function codeLabel(code: string | undefined, table: { code: string; label: string }[]): string {
  if (!code) return '-';
  const found = table.find((row) => row.code === code);
  return found ? `${code} — ${found.label}` : code;
}

function Field({ label, children, mono }: { label: string; children: React.ReactNode; mono?: boolean }) {
  return (
    <div>
      <dt className="text-sm font-semibold text-muted-foreground">{label}</dt>
      <dd className={`mt-1 ${mono ? 'font-mono text-sm' : ''}`}>{children}</dd>
    </div>
  );
}

export function GermplasmDetail() {
  // Legacy parameter name preserved (D6); value is the UUIDv7 publicId.
  const { germplasmDbId: publicId } = useParams<{ germplasmDbId: string }>();
  const queryClient = useQueryClient();

  const { data: accession, isLoading, error } = useQuery({
    queryKey: ['germplasm-accession', publicId],
    queryFn: () => getGermplasmAccession(publicId!),
    enabled: !!publicId,
  });

  const apiError = error instanceof GermplasmApiError ? error : null;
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

  if (error || !accession) {
    return (
      <div className="max-w-4xl mx-auto">
        <Card>
          <CardContent className="p-12 text-center space-y-3">
            <div className="text-6xl mb-4">🌱</div>
            <h2 className="text-2xl font-bold">
              {isNotFound ? 'Accession Not Found' : isBadId ? 'Invalid Accession Reference' : 'Error Loading Accession'}
            </h2>
            <p className="text-muted-foreground">
              {isNotFound
                ? 'No accession with that public id exists for this tenant.'
                : isBadId
                  ? 'The reference is not a valid UUIDv7 public id. Detail links carry the cell-issued publicId, not a legacy database id.'
                  : formatGermplasmApiError(error)}
            </p>
            {apiError && (
              <div className="flex flex-wrap gap-2 justify-center">
                <Badge variant="outline">code: {apiError.code}</Badge>
                <Badge variant="outline">status: {apiError.status}</Badge>
              </div>
            )}
            <div className="flex gap-3 justify-center">
              <Button asChild><Link to="/germplasm">← Back to Germplasm</Link></Button>
              {!isNotFound && !isBadId && (
                <Button variant="outline" onClick={() => queryClient.invalidateQueries({ queryKey: ['germplasm-accession', publicId] })}>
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
      <div className="flex flex-col sm:flex-row items-start sm:items-center justify-between gap-4">
        <div className="flex items-center gap-4">
          <Button variant="ghost" size="icon" asChild aria-label="Back to germplasm">
            <Link to="/germplasm">←</Link>
          </Button>
          <div>
            <h1 className="text-2xl lg:text-3xl font-bold font-mono">{accession.accessionNumber}</h1>
            <div className="flex flex-wrap gap-2 mt-1">
              {accession.accessionName && <Badge variant="secondary">{accession.accessionName}</Badge>}
              <Badge variant="outline" className="italic">{accession.genus} {accession.species}</Badge>
              {accession.replayed && <Badge variant="secondary">replayed</Badge>}
            </div>
          </div>
        </div>
        <div className="flex flex-wrap gap-2">
          <Button variant="outline" asChild>
            <Link to={`/selections?subjectRef=${encodeURIComponent(accession.publicId)}`}>View Verdicts</Link>
          </Button>
        </div>
      </div>

      <Card>
        <CardHeader><CardTitle>Authoritative Identity</CardTitle></CardHeader>
        <CardContent>
          <dl className="grid grid-cols-1 md:grid-cols-2 gap-4">
            <Field label="Accession Number (MCPD ACCENUMB, curator-assigned)" mono>{accession.accessionNumber}</Field>
            <Field label="Public ID (cell-issued UUIDv7)" mono>
              <span className="inline-flex items-center gap-1">
                <span className="bg-muted px-2 py-1 rounded break-all">{accession.publicId}</span>
                <CopyButton value={accession.publicId} label="accession public ID" />
              </span>
            </Field>
          </dl>
          <p className="mt-3 text-xs text-muted-foreground">
            The number is the agricultural identity (unique per tenant, never overwritten); the publicId is the platform identity cited opaquely by breeding parents and phenotype units. Neither is a legacy database id.
          </p>
        </CardContent>
      </Card>

      <div className="grid grid-cols-1 lg:grid-cols-2 gap-6">
        <Card>
          <CardHeader><CardTitle>Taxonomy</CardTitle></CardHeader>
          <CardContent>
            <dl className="grid grid-cols-2 gap-4">
              <Field label="Genus"><span className="italic">{accession.genus}</span></Field>
              <Field label="Species"><span className="italic">{accession.species}</span></Field>
              <Field label="Subtaxa"><span className="italic">{accession.subtaxa || '-'}</span></Field>
              <Field label="Accession Name">{accession.accessionName || '-'}</Field>
            </dl>
          </CardContent>
        </Card>

        <Card>
          <CardHeader><CardTitle>Origin & Acquisition</CardTitle></CardHeader>
          <CardContent>
            <dl className="grid grid-cols-2 gap-4">
              <Field label="Institute Code" mono>{accession.instituteCode || '-'}</Field>
              <Field label="Origin Country (ISO3)" mono>{accession.originCountry || '-'}</Field>
              <Field label="Acquisition Date (YYYYMMDD)" mono>{accession.acquisitionDate || '-'}</Field>
              <Field label="Biological Status">{codeLabel(accession.biologicalStatus, BIOLOGICAL_STATUSES)}</Field>
              <Field label="Storage Type">{codeLabel(accession.storageType, STORAGE_TYPES)}</Field>
            </dl>
          </CardContent>
        </Card>
      </div>

      <Card>
        <CardHeader><CardTitle>Pedigree Refs ({accession.pedigreeRefs.length})</CardTitle></CardHeader>
        <CardContent>
          {accession.pedigreeRefs.length === 0 ? (
            <p className="text-muted-foreground text-center py-4">No pedigree refs recorded — links are added at registration, never resolved here.</p>
          ) : (
            <div className="flex flex-wrap gap-2">
              {accession.pedigreeRefs.map((ref, i) => (
                <Badge key={i} variant="outline" className="font-mono">{ref}</Badge>
              ))}
            </div>
          )}
          <p className="mt-3 text-xs text-muted-foreground">Opaque plain strings stored verbatim — pedigree resolution lives in a later slice, not in this cell.</p>
        </CardContent>
      </Card>

      <Card><CardContent className="p-4 text-xs text-muted-foreground">Read through `GET /api/v2/germplasm/accessions/{'{publicId}'}` with tenant-gated admission. Provenance: one atomic commit (accession + local-first audit) at registration; this view derives nothing and owns nothing. Seed lots, observations, trials, images, and pedigree graphs are separate cells and intentionally absent here.</CardContent></Card>
    </div>
  );
}
