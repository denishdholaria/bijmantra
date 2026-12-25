/**
 * Germplasm Form — frozen contract accession registration, no BrAPI.
 * Creates one accession via `POST /api/v2/germplasm/accessions`.
 * Required: curator-assigned accessionNumber + genus + species. Optional:
 * the MCPD passport core exactly as the contract defines it (name, subtaxa,
 * institute code, ISO3 origin, YYYYMMDD acquisition date, restricted
 * biological-status/storage sets, opaque pedigree refs as plain text).
 */
import { useState } from 'react';
import { useForm } from 'react-hook-form';
import { useMutation } from '@tanstack/react-query';
import { Link, useNavigate } from 'react-router-dom';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Badge } from '@/components/ui/badge';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { toast } from 'sonner';
import {
  BIOLOGICAL_STATUSES,
  STORAGE_TYPES,
  createGermplasmAccession,
  formatGermplasmApiError,
  isRetryableGermplasmError,
  GermplasmApiError,
} from '@/capabilities/plant-breeding/germplasm/data/germplasmAccessions';

interface AccessionFormData {
  accessionNumber: string;
  accessionName: string;
  genus: string;
  species: string;
  subtaxa: string;
  instituteCode: string;
  originCountry: string;
  acquisitionDate: string;
  biologicalStatus: string;
  storageType: string;
  pedigreeRefs: string;
}

function errorDetail(error: unknown): string {
  if (error instanceof GermplasmApiError) {
    switch (error.code) {
      case 'idempotency_conflict':
        return 'Same idempotency key with different payload — not replayed. Mint a fresh submission to retry.';
      case 'invalid_input':
        return 'Invalid input — one of: reused accession number (422 number unique per tenant), bad number charset, genus/species without a letter or with unsafe chars, non-ISO3 origin, non-YYYYMMDD date, off-set MCPD code, or pedigree refs over 16 / over 128 chars.';
      case 'unauthorized':
        return 'Not authorized — missing or invalid Bearer or dev headers.';
      case 'tenant_scope':
        return 'Tenant scope denied.';
      case 'not_writer':
        return 'This instance is not the writer for your tenant.';
      case 'rate_limited':
        return 'Rate budget exhausted — retry in next window.';
      default:
        return formatGermplasmApiError(error);
    }
  }
  return formatGermplasmApiError(error);
}

export function GermplasmForm() {
  const navigate = useNavigate();
  const [success, setSuccess] = useState<{ publicId: string; accessionNumber: string; replayed: boolean } | null>(null);
  const { register, handleSubmit, watch, setValue, formState: { errors } } = useForm<AccessionFormData>({
    defaultValues: {
      accessionNumber: '', accessionName: '', genus: '', species: '', subtaxa: '',
      instituteCode: '', originCountry: '', acquisitionDate: '', biologicalStatus: '',
      storageType: '', pedigreeRefs: '',
    },
  });

  const mutation = useMutation({
    mutationFn: (data: AccessionFormData) =>
      createGermplasmAccession({
        accessionNumber: data.accessionNumber,
        accessionName: data.accessionName || undefined,
        genus: data.genus,
        species: data.species,
        subtaxa: data.subtaxa || undefined,
        instituteCode: data.instituteCode || undefined,
        originCountry: data.originCountry || undefined,
        acquisitionDate: data.acquisitionDate || undefined,
        biologicalStatus: data.biologicalStatus || undefined,
        storageType: data.storageType || undefined,
        pedigreeRefs: data.pedigreeRefs
          ? data.pedigreeRefs.split(/[\n,]+/).map((r) => r.trim()).filter((r) => r.length > 0)
          : undefined,
      }),
    retry: (count, err) => isRetryableGermplasmError(err) && count < 2,
    onSuccess: (res) => {
      setSuccess({ publicId: res.publicId, accessionNumber: res.accessionNumber, replayed: res.replayed });
      toast.success(res.replayed ? `Accession replayed: ${res.publicId}` : `Accession registered: ${res.accessionNumber}`);
    },
    onError: (err: unknown) => toast.error(errorDetail(err)),
  });

  return (
    <div className="max-w-3xl mx-auto space-y-6 animate-fade-in">
      <Card>
        <CardHeader>
          <div className="flex items-center gap-4">
            <Button variant="ghost" size="icon" asChild aria-label="Back to accessions"><Link to="/germplasm">←</Link></Button>
            <div>
              <CardTitle>Register Accession</CardTitle>
              <CardDescription>Frozen contract — curator number is the identity, UUIDv7 publicId is cell-issued, idempotent by key</CardDescription>
            </div>
          </div>
        </CardHeader>
        <CardContent>
          <form onSubmit={handleSubmit((data: any) => mutation.mutate(data))} className="space-y-6">
            <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
              <div className="space-y-2">
                <Label htmlFor="accessionNumber">Accession Number *</Label>
                <Input id="accessionNumber" {...register('accessionNumber', { required: 'Accession number is required.' })} placeholder="e.g., IRGC 117265" className="font-mono" />
                {errors.accessionNumber && <p className="text-sm text-red-600">{errors.accessionNumber.message}</p>}
                <p className="text-xs text-muted-foreground">MCPD ACCENUMB — 1..128 chars, A–Z a–z 0–9 . _ - :, unique per tenant, never overwritten</p>
              </div>
              <div className="space-y-2">
                <Label htmlFor="accessionName">Accession Name</Label>
                <Input id="accessionName" {...register('accessionName')} placeholder="e.g., IR64" />
                <p className="text-xs text-muted-foreground">Optional, 1..256 chars, stored verbatim</p>
              </div>
            </div>

            <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
              <div className="space-y-2">
                <Label htmlFor="genus">Genus *</Label>
                <Input id="genus" {...register('genus', { required: 'Genus is required.' })} placeholder="Oryza" className="italic" />
                {errors.genus && <p className="text-sm text-red-600">{errors.genus.message}</p>}
              </div>
              <div className="space-y-2">
                <Label htmlFor="species">Species *</Label>
                <Input id="species" {...register('species', { required: 'Species is required.' })} placeholder="sativa" className="italic" />
                {errors.species && <p className="text-sm text-red-600">{errors.species.message}</p>}
              </div>
              <div className="space-y-2">
                <Label htmlFor="subtaxa">Subtaxa</Label>
                <Input id="subtaxa" {...register('subtaxa')} placeholder="subsp. indica" className="italic" />
              </div>
            </div>
            <p className="text-xs text-muted-foreground">Taxa require a letter; charset letters, digits, space, dash, dot, apostrophe; ≤128 chars each.</p>

            <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
              <div className="space-y-2">
                <Label htmlFor="instituteCode">Institute Code</Label>
                <Input id="instituteCode" {...register('instituteCode')} placeholder="PHL001" className="font-mono" />
                <p className="text-xs text-muted-foreground">FAO WIEWS-style, 1..32 chars</p>
              </div>
              <div className="space-y-2">
                <Label htmlFor="originCountry">Origin Country</Label>
                <Input id="originCountry" {...register('originCountry')} placeholder="IND" maxLength={3} className="font-mono" onChange={(e) => setValue('originCountry', e.target.value.toUpperCase())} value={watch('originCountry')} />
                <p className="text-xs text-muted-foreground">MCPD ORIGCTY — strict ISO3 uppercase</p>
              </div>
              <div className="space-y-2">
                <Label htmlFor="acquisitionDate">Acquisition Date</Label>
                <Input id="acquisitionDate" {...register('acquisitionDate')} placeholder="20240115" className="font-mono" inputMode="numeric" maxLength={8} />
                <p className="text-xs text-muted-foreground">MCPD ACQDATE — frozen YYYYMMDD form, not a calendar date input</p>
              </div>
            </div>

            <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
              <div className="space-y-2">
                <Label>Biological Status (MCPD SAMPSTAT)</Label>
                <Select value={watch('biologicalStatus')} onValueChange={(v) => setValue('biologicalStatus', v === '__none' ? '' : v)}>
                  <SelectTrigger><SelectValue placeholder="Select status..." /></SelectTrigger>
                  <SelectContent>
                    <SelectItem value="__none">— none —</SelectItem>
                    {BIOLOGICAL_STATUSES.map((s) => (
                      <SelectItem key={s.code} value={s.code}>{s.code} — {s.label}</SelectItem>
                    ))}
                  </SelectContent>
                </Select>
                <p className="text-xs text-muted-foreground">Restricted set only — off-set codes are denied 422</p>
              </div>
              <div className="space-y-2">
                <Label>Storage Type (MCPD STORAGE)</Label>
                <Select value={watch('storageType')} onValueChange={(v) => setValue('storageType', v === '__none' ? '' : v)}>
                  <SelectTrigger><SelectValue placeholder="Select storage..." /></SelectTrigger>
                  <SelectContent>
                    <SelectItem value="__none">— none —</SelectItem>
                    {STORAGE_TYPES.map((s) => (
                      <SelectItem key={s.code} value={s.code}>{s.code} — {s.label}</SelectItem>
                    ))}
                  </SelectContent>
                </Select>
                <p className="text-xs text-muted-foreground">Restricted set only — off-set codes are denied 422</p>
              </div>
            </div>

            <div className="space-y-2">
              <Label htmlFor="pedigreeRefs">Pedigree Refs (one per line or comma-separated)</Label>
              <Textarea id="pedigreeRefs" {...register('pedigreeRefs')} rows={2} placeholder={'IR5657-33-2-1\nIR2061-465-1-5-5'} className="font-mono text-xs" />
              <p className="text-xs text-muted-foreground">Opaque plain strings, never UUID-parsed, never resolved — ≤16 refs, ≤128 chars each</p>
            </div>

            <div className="flex gap-3 pt-4 border-t">
              <Button type="submit" disabled={mutation.isPending} className="flex-1">
                {mutation.isPending ? 'Registering...' : 'Register Accession'}
              </Button>
              <Button variant="outline" asChild><Link to="/germplasm">Cancel</Link></Button>
            </div>
          </form>

          {mutation.isPending && <p className="mt-3 text-sm text-muted-foreground animate-pulse" aria-live="polite">Loading — registering accession via Rust gateway...</p>}

          {mutation.isError && (
            <div className="mt-4 rounded-lg border border-red-200 bg-red-50 p-4 text-red-900 dark:border-red-900/40 dark:bg-red-950/40 dark:text-red-100" role="alert">
              <p className="font-medium">{errorDetail(mutation.error)}</p>
              {mutation.error instanceof GermplasmApiError && (
                <div className="mt-2 flex flex-wrap gap-2">
                  <Badge variant="outline">code: {(mutation.error as GermplasmApiError).code}</Badge>
                  <Badge variant="outline">status: {(mutation.error as GermplasmApiError).status}</Badge>
                  {(mutation.error as GermplasmApiError).code === 'invalid_input' && <Badge variant="secondary">422 — reused number, bad charset, or off-contract MCPD field</Badge>}
                  {(mutation.error as GermplasmApiError).code === 'idempotency_conflict' && <Badge variant="secondary">409 — replay requires the original payload</Badge>}
                  {(mutation.error as GermplasmApiError).code === 'rate_limited' && <Badge variant="secondary">429 — identity budget</Badge>}
                  {(mutation.error as GermplasmApiError).code === 'unauthorized' && <Badge variant="secondary">401 — set VITE_DEV_TENANT_ID / ACTOR or Bearer</Badge>}
                </div>
              )}
            </div>
          )}

          {success && (
            <div className="mt-4 rounded-lg border border-emerald-200 bg-emerald-50 p-4 text-emerald-900 dark:border-emerald-900/40 dark:bg-emerald-950/40 dark:text-emerald-100" role="status">
              <div className="flex flex-wrap items-center gap-2">
                <Badge className="bg-emerald-600 text-white">{success.replayed ? 'Replayed' : 'Recorded'}</Badge>
                <span className="font-mono text-sm">{success.accessionNumber} → {success.publicId}</span>
                {success.replayed && <Badge variant="secondary">replayed — no second audit row</Badge>}
              </div>
              <p className="mt-2 text-sm">One atomic commit (idempotency + accession + audit). The number is now collision-proof in this tenant.</p>
              <div className="mt-3 flex gap-2">
                <Button size="sm" onClick={() => navigate(`/germplasm/${success.publicId}`)}>Inspect Passport</Button>
                <Button size="sm" variant="outline" asChild><Link to="/germplasm">Back to List</Link></Button>
              </div>
            </div>
          )}
        </CardContent>
      </Card>

      <Card><CardContent className="p-4 text-xs text-muted-foreground">States: loading (disabled + pulse), empty (pre-submit), error with explicit 409/422/401/403/429 codes + denial echo, success with replayed badge + publicId. IdempotencyKey and publicId are minted client-side (UUIDv7); the accession number stays curator-assigned and is never replaced by UUID. Pedigree refs are free text, not identifiers.</CardContent></Card>
    </div>
  );
}
