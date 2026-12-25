/**
 * Selection Verdict Form — frozen contract verdict registration, no BrAPI.
 * Records one breeder decision via `POST /api/v2/breeding/selections`:
 * opaque subject, restricted verdict, optional opaque trial context,
 * free-text notes. The subject picker reads the frozen cross and germplasm
 * lists at browser level (same tenant identity, no cell coupling) with manual
 * UUIDv7 paste as fallback. A well-formed but nonexistent subject UUID is
 * accepted and stored by design; the cell never resolves subjects. No edit
 * mode exists — the contract is append-only. No scores, models, or evidence
 * bindings: those remain deferred and must not be smuggled into notes.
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
import { Textarea } from '@/components/ui/textarea';
import { toast } from 'sonner';
import {
  SELECTION_DECISIONS,
  SelectionApiError,
  createSelectionVerdict,
  formatSelectionApiError,
  isRetryableSelectionError,
  type SelectionDecision,
} from '@/capabilities/plant-breeding/breeding-workflows/data/selectionVerdicts';
import {
  listBreedingCrosses,
} from '@/capabilities/plant-breeding/breeding-workflows/data/breedingCrosses';
import {
  listGermplasmAccessions,
} from '@/capabilities/plant-breeding/germplasm/data/germplasmAccessions';
import {
  listTrialTrials,
} from '@/capabilities/plant-breeding/trials/data/trialRecords';

interface VerdictFormData {
  code: string;
  name: string;
  subjectRef: string;
  decision: SelectionDecision | '';
  trialRef: string;
  notes: string;
}

function errorDetail(error: unknown): string {
  if (error instanceof SelectionApiError) {
    switch (error.code) {
      case 'idempotency_conflict':
        return 'Same idempotency key with different payload — not replayed. Mint a fresh submission to retry.';
      case 'invalid_input':
        return 'Invalid input — one of: reused code (unique per tenant), bad code charset, malformed subject/trial UUID, or off-vocabulary verdict.';
      case 'unauthorized':
        return 'Not authorized — missing or invalid Bearer or dev headers.';
      case 'tenant_scope':
        return 'Tenant scope denied.';
      case 'not_writer':
        return 'This instance is not the writer for your tenant.';
      case 'rate_limited':
        return 'Rate budget exhausted — retry in next window.';
      default:
        return formatSelectionApiError(error);
    }
  }
  return formatSelectionApiError(error);
}

export function SelectionForm() {
  const navigate = useNavigate();
  // Navigation context (e.g. /selections/new?subject=<uuid>&trial=<uuid> from a
  // cross or trial page) seeds mount-time defaults ONCE. User edits win:
  // nothing below ever writes URL values back into edited state.
  const [searchParams] = useSearchParams();
  const [navParams] = useState(() => new URLSearchParams(searchParams.toString()));
  const [success, setSuccess] = useState<{ publicId: string; code: string; replayed: boolean } | null>(null);
  const { register, handleSubmit, watch, setValue, formState: { errors } } = useForm<VerdictFormData>({
    defaultValues: {
      code: '', name: '',
      subjectRef: readNavParam(navParams, 'subject'),
      decision: '', trialRef: readNavParam(navParams, 'trial'), notes: '',
    },
  });

  const { data: crossesData, isLoading: crossesLoading } = useQuery({
    queryKey: ['breeding-crosses-for-verdict'],
    queryFn: () => listBreedingCrosses({ page: 1, pageSize: 100 }),
  });
  const { data: germplasmData, isLoading: germplasmLoading } = useQuery({
    queryKey: ['germplasm-for-verdict'],
    queryFn: () => listGermplasmAccessions({ page: 1, pageSize: 100 }),
  });
  const { data: trialsData, isLoading: trialsLoading } = useQuery({
    queryKey: ['trials-for-verdict'],
    queryFn: () => listTrialTrials({ page: 1, pageSize: 100 }),
  });
  const crosses = crossesData?.data ?? [];
  const accessions = germplasmData?.data ?? [];
  const trials = trialsData?.data ?? [];
  const subjectOptionsLoading = crossesLoading || germplasmLoading;

  const mutation = useMutation({
    mutationFn: (data: VerdictFormData) =>
      createSelectionVerdict({
        code: data.code,
        name: data.name,
        subjectRef: data.subjectRef,
        decision: data.decision as SelectionDecision,
        trialRef: data.trialRef || undefined,
        notes: data.notes || undefined,
      }),
    retry: (count, err) => isRetryableSelectionError(err) && count < 2,
    onSuccess: (res) => {
      setSuccess({ publicId: res.publicId, code: res.code, replayed: res.replayed });
      toast.success(res.replayed ? `Verdict replayed: ${res.publicId}` : `Verdict recorded: ${res.code}`);
    },
    onError: (err: unknown) => toast.error(errorDetail(err)),
  });

  const subjectValue = watch('subjectRef');
  const trialValue = watch('trialRef');

  return (
    <div className="max-w-3xl mx-auto space-y-6 animate-fade-in">
      <Card>
        <CardHeader>
          <div className="flex items-center gap-4">
            <Button variant="ghost" size="icon" asChild aria-label="Back to verdicts"><Link to="/selections">←</Link></Button>
            <div>
              <CardTitle>Record Verdict</CardTitle>
              <CardDescription>Frozen contract — opaque subject, restricted verdict, idempotent by key. A verdict, not a recommendation.</CardDescription>
            </div>
          </div>
        </CardHeader>
        <CardContent>
          <form onSubmit={handleSubmit((data: any) => mutation.mutate(data))} className="space-y-6">
            <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
              <div className="space-y-2">
                <Label htmlFor="verdict-code">Code *</Label>
                <Input id="verdict-code" {...register('code', { required: 'Code is required.' })} placeholder="e.g., SEL-2024-001" className="font-mono" />
                {errors.code && <p className="text-sm text-red-600">{errors.code.message}</p>}
                <p className="text-xs text-muted-foreground">1..128 chars, A–Z a–z 0–9 . _ - :, unique per tenant</p>
              </div>
              <div className="space-y-2">
                <Label htmlFor="verdict-name">Name *</Label>
                <Input id="verdict-name" {...register('name', { required: 'Name is required.' })} placeholder="e.g., Rabi shortlist round 1" />
                {errors.name && <p className="text-sm text-red-600">{errors.name.message}</p>}
              </div>
            </div>

            <div className="space-y-2">
              <Label>Subject * (opaque — a cross or accession UUID)</Label>
              <Select
                value={(crosses.some((c) => c.publicId === subjectValue) || accessions.some((a) => a.publicId === subjectValue)) ? subjectValue : ''}
                onValueChange={(v) => setValue('subjectRef', v)}
              >
                <SelectTrigger><SelectValue placeholder={subjectOptionsLoading ? 'Loading subjects...' : 'Select cross or accession...'} /></SelectTrigger>
                <SelectContent>
                  {crosses.map((c) => (
                    <SelectItem key={c.publicId} value={c.publicId}>cross {c.code} — {c.name}</SelectItem>
                  ))}
                  {accessions.map((a) => (
                    <SelectItem key={a.publicId} value={a.publicId}>accession {a.accessionNumber}{a.accessionName ? ` — ${a.accessionName}` : ''}</SelectItem>
                  ))}
                </SelectContent>
              </Select>
              <Input
                value={subjectValue}
                onChange={(e) => setValue('subjectRef', e.target.value)}
                placeholder="…or paste subject UUIDv7"
                className="font-mono text-xs mt-2"
                aria-label="Subject UUID"
              />
              {readNavParam(navParams, 'subject') && (
                <p className="text-xs text-emerald-600">Carried from navigation — edit freely; your input always wins over carried context.</p>
              )}
              {crosses.length === 0 && accessions.length === 0 && !subjectOptionsLoading && (
                <p className="text-xs text-amber-600">No crosses or accessions listed for this tenant yet — paste a UUID. Well-formed but nonexistent UUIDs are accepted and stored opaque by design.</p>
              )}
              <p className="text-xs text-muted-foreground">Shape-checked UUID, never resolved. No germplasm/cross read happens in the write path.</p>
            </div>

            <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
              <div className="space-y-2">
                <Label>Verdict *</Label>
                <Select value={watch('decision')} onValueChange={(v) => setValue('decision', v as SelectionDecision)}>
                  <SelectTrigger><SelectValue placeholder="Select verdict..." /></SelectTrigger>
                  <SelectContent>
                    {SELECTION_DECISIONS.map((d) => (
                      <SelectItem key={d.code} value={d.code}>{d.code} — {d.label}</SelectItem>
                    ))}
                  </SelectContent>
                </Select>
                <p className="text-xs text-muted-foreground">Restricted set only — anything else is denied 422. This is the full vocabulary.</p>
              </div>
              <div className="space-y-2">
                <Label>Trial context (optional, opaque)</Label>
                <Select
                  value={trials.some((t) => t.publicId === trialValue) ? trialValue : ''}
                  onValueChange={(v) => setValue('trialRef', v)}
                >
                  <SelectTrigger><SelectValue placeholder={trialsLoading ? 'Loading trials...' : 'No trial context'} /></SelectTrigger>
                  <SelectContent>
                    {trials.map((t) => (
                      <SelectItem key={t.publicId} value={t.publicId}>{t.code} — {t.name}</SelectItem>
                    ))}
                  </SelectContent>
                </Select>
                <Input
                  value={trialValue}
                  onChange={(e) => setValue('trialRef', e.target.value)}
                  placeholder="…or paste trial UUIDv7 (optional)"
                  className="font-mono text-xs mt-2"
                  aria-label="Trial UUID"
                />
              </div>
            </div>

            <div className="space-y-2">
              <Label htmlFor="verdict-notes">Notes (human rationale, optional)</Label>
              <Textarea id="verdict-notes" {...register('notes')} rows={3} placeholder="Why this verdict — field observations, discussion outcome... (≤1000)" />
              <p className="text-xs text-muted-foreground">Free text rationale only. Machine references (scores, models, evidence digests) belong in ruled fields or not at all — never smuggle them here.</p>
            </div>

            <div className="flex gap-3 pt-4 border-t">
              <Button type="submit" disabled={mutation.isPending} className="flex-1">
                {mutation.isPending ? 'Recording...' : 'Record Verdict'}
              </Button>
              <Button variant="outline" asChild><Link to="/selections">Cancel</Link></Button>
            </div>
          </form>

          {mutation.isPending && <p className="mt-3 text-sm text-muted-foreground animate-pulse" aria-live="polite">Loading — registering verdict via Rust gateway...</p>}

          {mutation.isError && (
            <div className="mt-4 rounded-lg border border-red-200 bg-red-50 p-4 text-red-900 dark:border-red-900/40 dark:bg-red-950/40 dark:text-red-100" role="alert">
              <p className="font-medium">{errorDetail(mutation.error)}</p>
              {mutation.error instanceof SelectionApiError && (
                <div className="mt-2 flex flex-wrap gap-2">
                  <Badge variant="outline">code: {(mutation.error as SelectionApiError).code}</Badge>
                  <Badge variant="outline">status: {(mutation.error as SelectionApiError).status}</Badge>
                  {(mutation.error as SelectionApiError).code === 'invalid_input' && <Badge variant="secondary">422 — reused code, malformed UUID, or off-vocabulary verdict</Badge>}
                  {(mutation.error as SelectionApiError).code === 'idempotency_conflict' && <Badge variant="secondary">409 — replay requires the original payload</Badge>}
                  {(mutation.error as SelectionApiError).code === 'rate_limited' && <Badge variant="secondary">429 — identity budget</Badge>}
                  {(mutation.error as SelectionApiError).code === 'unauthorized' && <Badge variant="secondary">401 — set VITE_DEV_TENANT_ID / ACTOR or Bearer</Badge>}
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
              <p className="mt-2 text-sm">One atomic commit (idempotency + verdict + audit). The verdict is a breeding record.</p>
              <div className="mt-3 flex gap-2">
                <Button size="sm" onClick={() => navigate(`/selections/${success.publicId}`)}>Inspect Verdict</Button>
                <Button size="sm" variant="outline" asChild><Link to="/selections">Back to List</Link></Button>
              </div>
            </div>
          )}
        </CardContent>
      </Card>

      <Card><CardContent className="p-4 text-xs text-muted-foreground">States: loading (disabled + pulse), empty (pre-submit), error with explicit 409/422/401/403/429 codes + denial echo, success with replayed badge + publicId. IdempotencyKey and publicId minted client-side (UUIDv7); the code stays curator-assigned. No edit mode, no scores, no evidence bindings — none exists in the contract.</CardContent></Card>
    </div>
  );
}
