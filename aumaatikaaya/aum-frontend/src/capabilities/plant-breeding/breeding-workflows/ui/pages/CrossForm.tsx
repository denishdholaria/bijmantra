/**
 * Cross Form — frozen contract cross registration, no BrAPI.
 * Creates one cross via `POST /api/v2/breeding/crosses` inside an
 * existence-gated project. Parents are opaque UUIDv7 references: pick from
 * the germplasm accession registry (same tenant identity, browser-level read
 * of the frozen germplasm contract — no cell coupling) or paste UUIDs
 * directly. A well-formed but nonexistent parent UUID is accepted and stored
 * by design; the cell never resolves parents. No edit mode exists — the
 * contract is append-only.
 */
import { useState } from 'react';
import { readNavParam } from '@/shared/lib/nav-params';
import { useForm } from 'react-hook-form';
import { useMutation, useQuery } from '@tanstack/react-query';
import { Link, useNavigate, useSearchParams } from 'react-router-dom';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Badge } from '@/components/ui/badge';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { toast } from 'sonner';
import {
  BreedingApiError,
  createBreedingCross,
  formatBreedingApiError,
  isRetryableBreedingError,
  listBreedingProjects,
} from '@/capabilities/plant-breeding/breeding-workflows/data/breedingCrosses';
import {
  listGermplasmAccessions,
} from '@/capabilities/plant-breeding/germplasm/data/germplasmAccessions';

interface CrossFormData {
  code: string;
  name: string;
  projectRef: string;
  femaleParent: string;
  maleParent: string;
  crossType: string;
  generation: string;
  plannedCrossRef: string;
}

function errorDetail(error: unknown): string {
  if (error instanceof BreedingApiError) {
    switch (error.code) {
      case 'idempotency_conflict':
        return 'Same idempotency key with different payload — not replayed. Mint a fresh submission to retry.';
      case 'invalid_input':
        return 'Invalid input — one of: reused code (unique per tenant per kind), bad code charset, unknown project (must exist in your tenant), malformed parent UUID, or over-long text.';
      case 'unauthorized':
        return 'Not authorized — missing or invalid Bearer or dev headers.';
      case 'tenant_scope':
        return 'Tenant scope denied — the project or record belongs to another tenant.';
      case 'not_writer':
        return 'This instance is not the writer for your tenant.';
      case 'rate_limited':
        return 'Rate budget exhausted — retry in next window.';
      default:
        return formatBreedingApiError(error);
    }
  }
  return formatBreedingApiError(error);
}

export function CrossForm() {
  const navigate = useNavigate();
  // Navigation context (e.g. /crosses/new?femaleParent=<uuid> from a germplasm
  // page) seeds mount-time defaults ONCE. User edits win: nothing below ever
  // writes URL values back into edited state.
  const [searchParams] = useSearchParams();
  const [navParams] = useState(() => new URLSearchParams(searchParams.toString()));
  const [success, setSuccess] = useState<{ publicId: string; code: string; replayed: boolean } | null>(null);
  const { register, handleSubmit, watch, setValue, formState: { errors } } = useForm<CrossFormData>({
    defaultValues: {
      code: '', name: '', projectRef: '',
      femaleParent: readNavParam(navParams, 'femaleParent'), maleParent: '',
      crossType: '', generation: '', plannedCrossRef: '',
    },
  });

  const { data: projectsData, isLoading: projectsLoading } = useQuery({
    queryKey: ['breeding-projects-for-cross'],
    queryFn: () => listBreedingProjects({ page: 1, pageSize: 100 }),
  });
  const projects = projectsData?.data ?? [];

  const { data: germplasmData, isLoading: germplasmLoading, isError: germplasmError } = useQuery({
    queryKey: ['germplasm-for-cross-parents'],
    queryFn: () => listGermplasmAccessions({ page: 1, pageSize: 100 }),
  });
  const accessions = germplasmData?.data ?? [];

  const mutation = useMutation({
    mutationFn: (data: CrossFormData) =>
      createBreedingCross({
        code: data.code,
        name: data.name,
        projectRef: data.projectRef,
        plannedCrossRef: data.plannedCrossRef || undefined,
        femaleParent: data.femaleParent,
        maleParent: data.maleParent,
        crossType: data.crossType || undefined,
        generation: data.generation || undefined,
      }),
    retry: (count, err) => isRetryableBreedingError(err) && count < 2,
    onSuccess: (res) => {
      setSuccess({ publicId: res.publicId, code: res.code, replayed: res.replayed });
      toast.success(res.replayed ? `Cross replayed: ${res.publicId}` : `Cross recorded: ${res.code}`);
    },
    onError: (err: unknown) => toast.error(errorDetail(err)),
  });

  const parentPicker = (
    field: 'femaleParent' | 'maleParent',
    label: string,
    symbol: string,
  ) => (
    <div className="space-y-2">
      <Label>{label} {symbol} *</Label>
      {/* Select shows the value only when it matches a listed option; pasted
          UUIDs stay in the input below. Never gate display on string length:
          length-coupled Select values clear sibling controlled inputs. */}
      <Select
        value={accessions.some((a) => a.publicId === watch(field)) ? watch(field) : ''}
        onValueChange={(v) => setValue(field, v)}
      >
        <SelectTrigger><SelectValue placeholder={germplasmLoading ? 'Loading accessions...' : germplasmError ? 'Registry unavailable — paste UUID below' : 'Select accession...'} /></SelectTrigger>
        <SelectContent>
          {accessions.map((a) => (
            <SelectItem key={a.publicId} value={a.publicId}>
              {a.accessionNumber}{a.accessionName ? ` — ${a.accessionName}` : ''} · {a.genus} {a.species}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
      <Input
        value={watch(field)}
        onChange={(e) => setValue(field, e.target.value)}
        placeholder="…or paste parent UUIDv7"
        className="font-mono text-xs"
        aria-label={`${label} UUID`}
      />
      {accessions.length === 0 && !germplasmLoading && (
        <p className="text-xs text-amber-600">No accessions listed for this tenant — register some in Germplasm first, or paste a UUID. Well-formed but nonexistent UUIDs are accepted and stored opaque by design.</p>
      )}
    </div>
  );

  return (
    <div className="max-w-3xl mx-auto space-y-6 animate-fade-in">
      <Card>
        <CardHeader>
          <div className="flex items-center gap-4">
            <Button variant="ghost" size="icon" asChild aria-label="Back to crosses"><Link to="/crosses">←</Link></Button>
            <div>
              <CardTitle>Create Cross</CardTitle>
              <Link className="text-sm underline" to="/crosses/lineage">Plan Cross and Record Offspring</Link>
              <CardDescription>Frozen contract — project-gated, opaque parents, idempotent by key. A cross without a plan is first-class.</CardDescription>
            </div>
          </div>
        </CardHeader>
        <CardContent>
          <form onSubmit={handleSubmit((data: any) => mutation.mutate(data))} className="space-y-6">
            <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
              <div className="space-y-2">
                <Label htmlFor="cross-code">Code *</Label>
                <Input id="cross-code" {...register('code', { required: 'Code is required.' })} placeholder="e.g., IR8xPETA" className="font-mono" />
                {errors.code && <p className="text-sm text-red-600">{errors.code.message}</p>}
                <p className="text-xs text-muted-foreground">1..128 chars, A–Z a–z 0–9 . _ - :, unique per tenant</p>
              </div>
              <div className="space-y-2">
                <Label htmlFor="cross-name">Name *</Label>
                <Input id="cross-name" {...register('name', { required: 'Name is required.' })} placeholder="e.g., IR8 x Peta" />
                {errors.name && <p className="text-sm text-red-600">{errors.name.message}</p>}
              </div>
            </div>

            <div className="space-y-2">
              <Label>Project * (must exist in tenant)</Label>
              <Select value={watch('projectRef')} onValueChange={(v) => setValue('projectRef', v)}>
                <SelectTrigger><SelectValue placeholder={projectsLoading ? 'Loading projects...' : 'Select project'} /></SelectTrigger>
                <SelectContent>
                  {projects.map((p) => (
                    <SelectItem key={p.publicId} value={p.publicId}>{p.code} — {p.name}</SelectItem>
                  ))}
                </SelectContent>
              </Select>
              <Input value={watch('projectRef')} onChange={(e) => setValue('projectRef', e.target.value)} placeholder="…or paste project publicId UUIDv7" className="font-mono text-xs mt-2" aria-label="Project ref UUID" />
              {projects.length === 0 && !projectsLoading && <p className="text-xs text-amber-600">No projects in this tenant yet — create one at /crossingprojects first. Unknown projectRef is denied 422.</p>}
            </div>

            <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
              {parentPicker('femaleParent', 'Female Parent', '♀')}
              {parentPicker('maleParent', 'Male Parent', '♂')}
            </div>
            {readNavParam(navParams, 'femaleParent') && (
              <p className="text-xs text-emerald-600">Female parent carried from navigation — edit freely; your input always wins over carried context.</p>
            )}
            <p className="text-xs text-muted-foreground">Parents are opaque UUID references — shape-checked, never resolved. No germplasm read happens in the write path; nonexistent-but-well-formed UUIDs are stored, not rejected.</p>

            <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
              <div className="space-y-2">
                <Label htmlFor="cross-type">Cross Type</Label>
                <Input id="cross-type" {...register('crossType')} placeholder="e.g., biparental" />
              </div>
              <div className="space-y-2">
                <Label htmlFor="generation">Generation</Label>
                <Input id="generation" {...register('generation')} placeholder="e.g., F1" />
              </div>
              <div className="space-y-2">
                <Label htmlFor="plannedCrossRef">Planned Cross Ref</Label>
                <Input id="plannedCrossRef" {...register('plannedCrossRef')} placeholder="optional UUIDv7" className="font-mono text-xs" />
              </div>
            </div>
            <p className="text-xs text-muted-foreground">Free text ≤64/≤32; planned-cross link is optional and opaque — no planner workflow is created to populate it.</p>

            <div className="flex gap-3 pt-4 border-t">
              <Button type="submit" disabled={mutation.isPending} className="flex-1">
                {mutation.isPending ? 'Recording...' : 'Record Cross'}
              </Button>
              <Button variant="outline" asChild><Link to="/crosses">Cancel</Link></Button>
            </div>
          </form>

          {mutation.isPending && <p className="mt-3 text-sm text-muted-foreground animate-pulse" aria-live="polite">Loading — registering cross via Rust gateway...</p>}

          {mutation.isError && (
            <div className="mt-4 rounded-lg border border-red-200 bg-red-50 p-4 text-red-900 dark:border-red-900/40 dark:bg-red-950/40 dark:text-red-100" role="alert">
              <p className="font-medium">{errorDetail(mutation.error)}</p>
              {mutation.error instanceof BreedingApiError && (
                <div className="mt-2 flex flex-wrap gap-2">
                  <Badge variant="outline">code: {(mutation.error as BreedingApiError).code}</Badge>
                  <Badge variant="outline">status: {(mutation.error as BreedingApiError).status}</Badge>
                  {(mutation.error as BreedingApiError).code === 'invalid_input' && <Badge variant="secondary">422 — reused code, unknown project, malformed UUID, or bad text</Badge>}
                  {(mutation.error as BreedingApiError).code === 'idempotency_conflict' && <Badge variant="secondary">409 — replay requires the original payload</Badge>}
                  {(mutation.error as BreedingApiError).code === 'rate_limited' && <Badge variant="secondary">429 — identity budget</Badge>}
                  {(mutation.error as BreedingApiError).code === 'unauthorized' && <Badge variant="secondary">401 — set VITE_DEV_TENANT_ID / ACTOR or Bearer</Badge>}
                </div>
              )}
            </div>
          )}

          {success && (
            <div className="mt-4 rounded-lg border border-emerald-200 bg-emerald-50 p-4 text-emerald-900 dark:border-emerald-900/40 dark:bg-emerald-950/40 dark:text-emerald-100" role="status">
              <div className="flex flex-wrap items-center gap-2">
                <Badge className="bg-emerald-600 text-white">{success.replayed ? 'Replayed' : 'Recorded'}</Badge>
                <span className="font-mono text-sm">{success.code} → {success.publicId}</span>
                {success.replayed && <Badge variant="secondary">replayed — no second audit row</Badge>}
              </div>
              <p className="mt-2 text-sm">One atomic commit (idempotency + cross + audit). Parents stored exactly as supplied.</p>
              <div className="mt-3 flex gap-2">
                <Button size="sm" onClick={() => navigate(`/crosses/${success.publicId}`)}>Inspect Cross</Button>
                <Button size="sm" variant="outline" asChild><Link to="/crosses">Back to List</Link></Button>
              </div>
            </div>
          )}
        </CardContent>
      </Card>

      <Card><CardContent className="p-4 text-xs text-muted-foreground">States: loading (disabled + pulse), empty (pre-submit), error with explicit 409/422/401/403/429 codes + denial echo, success with replayed badge + publicId. IdempotencyKey and publicId minted client-side (UUIDv7); the code stays curator-assigned. No timestamps, attributes JSON, edit mode, or progeny fetching — none exists in the contract.</CardContent></Card>
    </div>
  );
}
