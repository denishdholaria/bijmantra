/**
 * Observation Unit Form — frozen contract, no BrAPI.
 * Creates one unit via `POST /api/v2/phenotype/units`.
 * Replaces `apiClient.observationService.createObservationUnits` BrAPI path.
 */
import { useState } from 'react';
import { useForm } from 'react-hook-form';
import { useMutation, useQuery } from '@tanstack/react-query';
import { Link, useNavigate } from 'react-router-dom';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Badge } from '@/components/ui/badge';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { toast } from 'sonner';
import {
  createPhenotypeUnit,
  formatPhenotypeApiError,
  isRetryablePhenotypeError,
  PhenotypeApiError,
} from '@/capabilities/plant-breeding/phenotyping/data/phenotypeObservations';
import { listTrialStudies } from '@/capabilities/plant-breeding/trials/data/trialRecords';
import { listGermplasmAccessions } from '@/capabilities/plant-breeding/germplasm/data/germplasmAccessions';

interface UnitFormData {
  code: string;
  name: string;
  level: string;
  germplasmRef: string;
  studyRef: string;
}

function errorDetail(error: unknown): { title: string; code?: string; status?: number } {
  if (error instanceof PhenotypeApiError) {
    switch (error.code) {
      case 'idempotency_conflict':
        return { title: 'Same idempotency key with different payload — not replayed.', code: error.code, status: error.status };
      case 'invalid_input':
        return { title: 'Code is reused, malformed, or a field violates the fence (code charset, name length, bad UUID).', code: error.code, status: error.status };
      case 'unauthorized':
        return { title: 'Not authorized — missing or invalid Bearer or dev headers.', code: error.code, status: error.status };
      case 'tenant_scope':
        return { title: 'Tenant scope denied — unit belongs to another tenant.', code: error.code, status: error.status };
      case 'not_writer':
        return { title: 'This instance is not the writer for your tenant.', code: error.code, status: error.status };
      case 'rate_limited':
        return { title: 'Rate budget exhausted — retry in next window.', code: error.code, status: error.status };
      default:
        return { title: formatPhenotypeApiError(error), code: error.code, status: error.status };
    }
  }
  return { title: formatPhenotypeApiError(error) };
}

export function ObservationUnitForm() {
  const navigate = useNavigate();
  const [success, setSuccess] = useState<{ publicId: string; code: string; replayed: boolean } | null>(null);
  const { register, handleSubmit, watch, setValue, formState: { errors } } = useForm<UnitFormData>({
    defaultValues: { code: '', name: '', level: '', germplasmRef: '', studyRef: '' },
  });
  const studiesQuery = useQuery({
    queryKey: ['trial-studies-for-observation-unit'],
    queryFn: () => listTrialStudies({ page: 1, pageSize: 100 }),
  });
  const germplasmQuery = useQuery({
    queryKey: ['germplasm-for-observation-unit'],
    queryFn: () => listGermplasmAccessions({ page: 1, pageSize: 100 }),
  });
  const studies = studiesQuery.data?.data ?? [];
  const accessions = germplasmQuery.data?.data ?? [];
  const studyRef = watch('studyRef');
  const germplasmRef = watch('germplasmRef');

  const mutation = useMutation({
    mutationFn: (data: UnitFormData) =>
      createPhenotypeUnit({
        code: data.code,
        name: data.name,
        level: data.level || undefined,
        germplasmRef: data.germplasmRef || undefined,
        studyRef: data.studyRef || undefined,
      }),
    retry: (count, err) => isRetryablePhenotypeError(err) && count < 2,
    onSuccess: (res) => {
      setSuccess({ publicId: res.publicId, code: res.code, replayed: res.replayed });
      toast.success(res.replayed ? `Unit replayed: ${res.publicId}` : `Unit created: ${res.code}`);
    },
    onError: (err: unknown) => {
      toast.error(errorDetail(err).title);
    },
  });

  return (
    <div className="max-w-3xl mx-auto space-y-6 animate-fade-in">
      <Card>
        <CardHeader>
          <div className="flex items-center gap-4">
            <Button variant="ghost" size="icon" asChild aria-label="Back to units"><Link to="/observationunits">←</Link></Button>
            <div>
              <CardTitle>Create Observation Unit</CardTitle>
              <CardDescription>Frozen contract — code unique per tenant, opaque refs never resolved, idempotent by key</CardDescription>
            </div>
          </div>
        </CardHeader>
        <CardContent>
          <form onSubmit={handleSubmit((data: any) => mutation.mutate(data))} className="space-y-6">
            <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
              <div className="space-y-2">
                <Label htmlFor="unit-code">Code *</Label>
                <Input id="unit-code" placeholder="e.g., PLOT-12" {...register('code', { required: 'Code is required.' })} />
                {errors.code && <p className="text-sm text-red-600">{errors.code.message}</p>}
                <p className="text-xs text-muted-foreground">1..128 chars, charset A-Za-z0-9._-:, unique per tenant per kind</p>
              </div>
              <div className="space-y-2">
                <Label htmlFor="unit-name">Name *</Label>
                <Input id="unit-name" placeholder="e.g., Northwest plot 12" {...register('name', { required: 'Name is required.' })} />
                {errors.name && <p className="text-sm text-red-600">{errors.name.message}</p>}
                <p className="text-xs text-muted-foreground">1..256 chars, stored verbatim</p>
              </div>
            </div>

            <div className="space-y-2">
              <Label htmlFor="unit-level">Level</Label>
              <Input id="unit-level" placeholder="e.g., plot | plant | row" {...register('level')} />
              <p className="text-xs text-muted-foreground">Optional free text 1..64; empty = omitted</p>
            </div>

            <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
              <div className="space-y-2">
                <Label htmlFor="unit-germplasm">Germplasm Ref (UUIDv7)</Label>
                <Select
                  value={accessions.some((accession) => accession.publicId === germplasmRef) ? germplasmRef : ''}
                  onValueChange={(value) => setValue('germplasmRef', value, { shouldDirty: true })}
                >
                  <SelectTrigger><SelectValue placeholder={germplasmQuery.isLoading ? 'Loading accessions...' : 'Select accession or paste UUID'} /></SelectTrigger>
                  <SelectContent>
                    {accessions.map((accession) => (
                      <SelectItem key={accession.publicId} value={accession.publicId}>
                        {accession.accessionNumber}{accession.accessionName ? ` — ${accession.accessionName}` : ''}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
                <Input id="unit-germplasm" placeholder="0199… opaque public id" {...register('germplasmRef')} className="font-mono text-xs" />
                <p className="text-xs text-muted-foreground">Selection is a browser convenience; the exact opaque ref is stored and never resolved.</p>
                {germplasmQuery.isError && (
                  <div className="flex items-center gap-2 text-xs text-red-600">
                    <span>Accession list unavailable.</span>
                    <Button type="button" variant="outline" size="sm" onClick={() => void germplasmQuery.refetch()}>Retry</Button>
                  </div>
                )}
                {!germplasmQuery.isLoading && !germplasmQuery.isError && accessions.length === 0 && (
                  <p className="text-xs text-amber-600">No accessions in the first 100 records; paste an exact UUID or refine from the accession registry.</p>
                )}
              </div>
              <div className="space-y-2">
                <Label htmlFor="unit-study">Study Ref (UUIDv7)</Label>
                <Select
                  value={studies.some((study) => study.publicId === studyRef) ? studyRef : ''}
                  onValueChange={(value) => setValue('studyRef', value, { shouldDirty: true })}
                >
                  <SelectTrigger><SelectValue placeholder={studiesQuery.isLoading ? 'Loading studies...' : 'Select study or paste UUID'} /></SelectTrigger>
                  <SelectContent>
                    {studies.map((study) => (
                      <SelectItem key={study.publicId} value={study.publicId}>
                        {study.code} — {study.name}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
                <Input id="unit-study" placeholder="0199… opaque public id" {...register('studyRef')} className="font-mono text-xs" />
                <p className="text-xs text-muted-foreground">Selection is a browser convenience; the exact opaque ref is stored and never resolved.</p>
                {studiesQuery.isError && (
                  <div className="flex items-center gap-2 text-xs text-red-600">
                    <span>Study list unavailable.</span>
                    <Button type="button" variant="outline" size="sm" onClick={() => void studiesQuery.refetch()}>Retry</Button>
                  </div>
                )}
                {!studiesQuery.isLoading && !studiesQuery.isError && studies.length === 0 && (
                  <p className="text-xs text-amber-600">No studies in the first 100 records; paste an exact UUID or refine from trial studies.</p>
                )}
              </div>
            </div>

            <div className="flex gap-3 pt-4 border-t">
              <Button type="submit" disabled={mutation.isPending} className="flex-1">
                {mutation.isPending ? 'Creating...' : 'Create Unit'}
              </Button>
              <Button variant="outline" asChild><Link to="/observationunits">Cancel</Link></Button>
            </div>
          </form>

          {mutation.isError && (
            <div className="mt-4 rounded-lg border border-red-200 bg-red-50 p-4 text-red-900 dark:border-red-900/40 dark:bg-red-950/40 dark:text-red-100">
              <p className="font-medium">{errorDetail(mutation.error).title}</p>
              {mutation.error instanceof PhenotypeApiError && (
                <p className="mt-1 text-xs tracking-wide">denial code: {(mutation.error as PhenotypeApiError).code} · status {(mutation.error as PhenotypeApiError).status} · {formatPhenotypeApiError(mutation.error)}</p>
              )}
              <div className="mt-2 flex flex-wrap gap-2">
                {mutation.error instanceof PhenotypeApiError && (mutation.error as PhenotypeApiError).code === 'invalid_input' && <Badge variant="outline">422 — check code/UUID/lengths</Badge>}
                {mutation.error instanceof PhenotypeApiError && (mutation.error as PhenotypeApiError).code === 'idempotency_conflict' && <Badge variant="outline">409 — replay requires original payload</Badge>}
                {mutation.error instanceof PhenotypeApiError && (mutation.error as PhenotypeApiError).code === 'rate_limited' && <Badge variant="outline">429 — identity budget</Badge>}
                {mutation.error instanceof PhenotypeApiError && (mutation.error as PhenotypeApiError).code === 'unauthorized' && <Badge variant="outline">401 — set VITE_DEV_TENANT_ID / ACTOR or Bearer</Badge>}
              </div>
            </div>
          )}

          {success && (
            <div className="mt-4 rounded-lg border border-emerald-200 bg-emerald-50 p-4 text-emerald-900 dark:border-emerald-900/40 dark:bg-emerald-950/40 dark:text-emerald-100">
              <div className="flex flex-wrap items-center gap-2">
                <Badge className="bg-emerald-600 text-white">{success.replayed ? 'Replayed' : 'Recorded'}</Badge>
                <span className="font-mono text-sm">{success.code} → {success.publicId}</span>
                {success.replayed && <Badge variant="secondary">replayed flag set — storage did not advance</Badge>}
              </div>
              <p className="mt-2 text-sm">One atomic commit (idempotency + unit row + audit). Observations may now reference this unit's publicId.</p>
              <div className="mt-3 flex gap-2">
                <Button size="sm" onClick={() => navigate('/observations/collect')}>Collect Observation</Button>
                <Button size="sm" variant="outline" asChild><Link to="/observationunits">Back to Units</Link></Button>
              </div>
            </div>
          )}
        </CardContent>
      </Card>

      <Card><CardContent className="p-4 text-xs text-muted-foreground">States: loading via button disabled, empty before submit, error with explicit 409/422/401/403/429, success with replayed indicator. IdempotencyKey and publicId are minted client-side (UUIDv7) and round-trip verbatim; value duplication check is by payload equality, not key-only.</CardContent></Card>
    </div>
  );
}
