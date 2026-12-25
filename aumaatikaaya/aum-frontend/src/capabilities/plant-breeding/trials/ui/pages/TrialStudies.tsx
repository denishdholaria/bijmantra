/**
 * Trial Studies — study records binding trial + location + season.
 * Frozen contract: `cell-shard-backend/boundary-trial/openapi/trial-v1.json`.
 * All three component refs must exist in-tenant (existence gates, never
 * joined); `layoutRefs` are plain bounded strings, never UUIDs, never
 * resolved. List filter is `search` literal prefix + exact `trialCode` only —
 * no location/season filtering exists in the contract.
 */
import { useState } from 'react';
import { readNavParam } from '@/shared/lib/nav-params';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Link, useSearchParams } from 'react-router-dom';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Badge } from '@/components/ui/badge';
import { Skeleton } from '@/components/ui/skeleton';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { RefreshCw } from 'lucide-react';
import { toast } from 'sonner';
import {
  TrialApiError,
  createTrialStudy,
  formatTrialApiError,
  isRetryableTrialError,
  listTrialLocations,
  listTrialSeasons,
  listTrialStudies,
  listTrialTrials,
} from '@/capabilities/plant-breeding/trials/data/trialRecords';

export function TrialStudies() {
  const queryClient = useQueryClient();
  const [code, setCode] = useState('');
  const [name, setName] = useState('');
  const [trialId, setTrialId] = useState('');
  const [locationId, setLocationId] = useState('');
  const [seasonId, setSeasonId] = useState('');
  const [studyType, setStudyType] = useState('');
  const [description, setDescription] = useState('');
  const [layoutRefsRaw, setLayoutRefsRaw] = useState('');
  const [success, setSuccess] = useState<{ publicId: string; code: string; layoutRefs: string[]; replayed: boolean } | null>(null);

  // List filters — contract surface only.
  const [searchParams] = useSearchParams();
  const [navParams] = useState(() => new URLSearchParams(searchParams.toString()));
  const [search, setSearch] = useState(() => readNavParam(navParams, 'search'));
  const [trialCode, setTrialCode] = useState(() => readNavParam(navParams, 'trialCode'));
  const [searchInput, setSearchInput] = useState(() => readNavParam(navParams, 'search'));
  const [trialCodeInput, setTrialCodeInput] = useState(() => readNavParam(navParams, 'trialCode'));
  const [page, setPage] = useState(1);
  const pageSize = 50;

  const trialsQuery = useQuery({ queryKey: ['trial-studies-trials'], queryFn: () => listTrialTrials({ page: 1, pageSize: 100 }) });
  const locationsQuery = useQuery({ queryKey: ['trial-studies-locations'], queryFn: () => listTrialLocations({ page: 1, pageSize: 100 }) });
  const seasonsQuery = useQuery({ queryKey: ['trial-studies-seasons'], queryFn: () => listTrialSeasons({ page: 1, pageSize: 100 }) });
  const trials = trialsQuery.data?.data ?? [];
  const locations = locationsQuery.data?.data ?? [];
  const seasons = seasonsQuery.data?.data ?? [];

  const studiesQuery = useQuery({
    queryKey: ['trial-studies', search, trialCode, page],
    queryFn: () => listTrialStudies({ search: search || undefined, trialCode: trialCode || undefined, page, pageSize }),
  });
  const studies = studiesQuery.data?.data ?? [];
  const total = studiesQuery.data?.pagination.total ?? 0;
  const totalPages = Math.max(1, Math.ceil(total / pageSize));

  const layoutRefs = layoutRefsRaw.split(',').map((r) => r.trim()).filter((r) => r.length > 0);
  const layoutRefsValid = layoutRefs.length <= 16 && layoutRefs.every((r) => r.length <= 128);
  const canSubmit =
    code.trim().length > 0 &&
    name.trim().length > 0 &&
    trialId.trim().length > 0 &&
    locationId.trim().length > 0 &&
    seasonId.trim().length > 0 &&
    layoutRefsValid;

  const mutation = useMutation({
    mutationFn: () =>
      createTrialStudy({
        code, name, trialId, locationId, seasonId,
        studyType: studyType || undefined,
        description: description || undefined,
        layoutRefs: layoutRefs.length > 0 ? layoutRefs : undefined,
      }),
    retry: (count, err) => isRetryableTrialError(err) && count < 2,
    onSuccess: (res) => {
      setSuccess({ publicId: res.publicId, code: res.code, layoutRefs: res.layoutRefs, replayed: res.replayed });
      toast.success(res.replayed ? `Study replayed: ${res.publicId}` : `Study recorded: ${res.code}`);
      queryClient.invalidateQueries({ queryKey: ['trial-studies'] });
      if (JSON.stringify(res.layoutRefs) !== JSON.stringify(layoutRefs)) {
        toast.error('Contract violation: cell returned different layoutRefs');
      }
    },
    onError: (err: unknown) => toast.error(formatTrialApiError(err)),
  });

  const errorDetail = (err: unknown) => {
    if (err instanceof TrialApiError) {
      switch (err.code) {
        case 'idempotency_conflict': return 'Same idempotency key with different payload (409 — not replayable).';
        case 'invalid_input':
          return 'Invalid input — one of: duplicate code (422, code unique per tenant per kind), bad code charset, unknown trialId/locationId/seasonId (each must exist in your tenant), layoutRefs over 16 or over 128 chars.';
        case 'tenant_scope': return 'A referenced record does not exist in your tenant scope (cross-tenant refs are 422 invalid_input).';
        case 'unauthorized': return '401 — missing/invalid OIDC bearer or dev headers.';
        case 'rate_limited': return '429 — identity rate budget exhausted.';
        case 'not_ready': return '503 not_ready — store unavailable.';
        default: return formatTrialApiError(err);
      }
    }
    return err instanceof Error ? err.message : 'Failed to record study.';
  };

  const refSelect = (
    label: string,
    value: string,
    onChange: (v: string) => void,
    options: { publicId: string; code: string; name: string }[],
    isLoading: boolean,
    missingHint: string,
  ) => (
    <div className="space-y-2">
      <Label>{label} * (must exist in tenant)</Label>
      <Select value={value} onValueChange={onChange}>
        <SelectTrigger><SelectValue placeholder={isLoading ? 'Loading...' : `Select ${label.toLowerCase()}`} /></SelectTrigger>
        <SelectContent>
          {options.map((o) => (
            <SelectItem key={o.publicId} value={o.publicId}>{o.code} — {o.name}</SelectItem>
          ))}
        </SelectContent>
      </Select>
      <Input value={value} onChange={(e) => onChange(e.target.value)} placeholder="…or paste publicId UUIDv7" className="font-mono text-xs mt-2" aria-label={`${label} UUID`} />
      {options.length === 0 && !isLoading && <p className="text-xs text-amber-600">{missingHint}</p>}
    </div>
  );

  return (
    <div className="max-w-4xl mx-auto space-y-6 animate-fade-in">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-2xl lg:text-3xl font-bold">Trial Studies</h1>
          <p className="text-muted-foreground mt-1">One study binds one trial + one location + one season — all gated, all opaque</p>
        </div>
        <Button variant="outline" asChild><Link to="/trial-setup">← Setup</Link></Button>
      </div>

      <Card>
        <CardHeader>
          <CardTitle>Record Study</CardTitle>
          <CardDescription>Code unique per tenant per kind · refs existence-gated, never joined · layoutRefs plain strings ≤128 × ≤16</CardDescription>
        </CardHeader>
        <CardContent className="space-y-4">
          <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
            <div className="space-y-2"><Label htmlFor="study-code">Code *</Label><Input id="study-code" value={code} onChange={(e) => setCode(e.target.value)} placeholder="ST24-HYD" /></div>
            <div className="space-y-2"><Label htmlFor="study-name">Name *</Label><Input id="study-name" value={name} onChange={(e) => setName(e.target.value)} placeholder="Hyderabad kharif study" /></div>
          </div>

          {refSelect('Trial', trialId, setTrialId, trials, trialsQuery.isLoading, 'No trials in this tenant yet — record program + trial in Setup first. Unknown trialId will be denied 422.')}
          {refSelect('Location', locationId, setLocationId, locations, locationsQuery.isLoading, 'No locations in this tenant yet — record one in Setup first.')}
          {refSelect('Season', seasonId, setSeasonId, seasons, seasonsQuery.isLoading, 'No seasons in this tenant yet — record one in Setup first.')}

          <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
            <div className="space-y-2"><Label htmlFor="study-type">Study type</Label><Input id="study-type" value={studyType} onChange={(e) => setStudyType(e.target.value)} placeholder="phenotyping (≤64)" /></div>
            <div className="space-y-2"><Label htmlFor="study-description">Description</Label><Input id="study-description" value={description} onChange={(e) => setDescription(e.target.value)} placeholder="Optional (≤1000)" /></div>
          </div>
          <div className="space-y-2">
            <Label htmlFor="study-layoutRefs">Layout refs (comma-separated, optional)</Label>
            <Input id="study-layoutRefs" value={layoutRefsRaw} onChange={(e) => setLayoutRefsRaw(e.target.value)} placeholder="LAYOUT-1, LAYOUT-2" className="font-mono text-xs" />
            <p className="text-xs text-muted-foreground">Opaque links, not data — stored verbatim, never resolved. NOT UUIDs. {layoutRefs.length}/16 refs {!layoutRefsValid && <span className="text-red-600">— over bound (16 refs or 128 chars each), will be denied 422.</span>}</p>
          </div>

          <div className="flex gap-4">
            <Button onClick={() => mutation.mutate()} disabled={!canSubmit || mutation.isPending} className="flex-1">
              {mutation.isPending ? 'Recording...' : 'Record Study'}
            </Button>
            <Button variant="outline" onClick={() => { setCode(''); setName(''); setLayoutRefsRaw(''); setSuccess(null); }}>Reset</Button>
          </div>
          {!canSubmit && <p className="text-xs text-muted-foreground">Required: code, name, trialId + locationId + seasonId (all existing in tenant){!layoutRefsValid && ', layoutRefs within bound'}.</p>}
          {mutation.isPending && <p className="text-sm text-muted-foreground animate-pulse" aria-live="polite">Loading — registering study via Rust gateway...</p>}

          {mutation.isError && (
            <div className="rounded-lg border border-red-200 bg-red-50 p-4 text-red-900 dark:border-red-900/40 dark:bg-red-950/40 dark:text-red-100" role="alert">
              <p className="font-medium">{errorDetail(mutation.error)}</p>
              {mutation.error instanceof TrialApiError && (
                <p className="mt-1 text-xs tracking-wide">denial code: {(mutation.error as TrialApiError).code} · status {(mutation.error as TrialApiError).status}</p>
              )}
              <div className="mt-2 flex flex-wrap gap-2">
                {mutation.error instanceof TrialApiError && (mutation.error as TrialApiError).code === 'invalid_input' && <Badge variant="outline">422 — missing ref, bad UUID/code, duplicate code, or layoutRefs over bound</Badge>}
                {mutation.error instanceof TrialApiError && (mutation.error as TrialApiError).code === 'idempotency_conflict' && <Badge variant="outline">409 — fresh key required</Badge>}
                {mutation.error instanceof TrialApiError && (mutation.error as TrialApiError).code === 'rate_limited' && <Badge variant="outline">429 — wait next window</Badge>}
                {mutation.error instanceof TrialApiError && (mutation.error as TrialApiError).code === 'unauthorized' && <Badge variant="outline">401 — set VITE_DEV_* or bearer</Badge>}
              </div>
              <p className="mt-2 text-xs">Each unknown component (trial, location, season) is denied independently as 422 invalid_input — cross-tenant refs never satisfy the gate.</p>
            </div>
          )}

          {mutation.isSuccess && success && (
            <div className="rounded-lg border border-emerald-200 bg-emerald-50 p-4 text-emerald-900 dark:border-emerald-900/40 dark:bg-emerald-950/40 dark:text-emerald-100" role="status">
              <div className="flex flex-wrap items-center gap-2">
                <Badge className="bg-emerald-600 text-white">{success.replayed ? 'Replayed' : 'Recorded'}</Badge>
                <span className="font-mono text-sm">{success.code} → {success.publicId}</span>
                {success.replayed && <Badge variant="secondary">replayed — no second audit row</Badge>}
              </div>
              <p className="mt-2 text-sm font-mono">layoutRefs: [{success.layoutRefs.join(', ') || '—'}] stored verbatim</p>
              <p className="mt-1 text-xs">One atomic commit (idempotency + study + audit). All three component refs were gated.</p>
            </div>
          )}

          {success === null && !mutation.isPending && !mutation.isError && (
            <div className="rounded-lg border border-dashed p-4 text-center text-sm text-muted-foreground">Empty before first submit — complete sections 1–4 in Setup, then bind them here. The cell fails closed on any 409/422/401/403/429 without advancing storage.</div>
          )}
        </CardContent>
      </Card>

      <Card>
        <CardHeader><CardTitle>Studies — page {page} of {totalPages} ({total} total)</CardTitle></CardHeader>
        <CardContent className="p-0">
          <div className="p-4 border-b">
            <form
              className="flex flex-col sm:flex-row gap-3"
              onSubmit={(e) => { e.preventDefault(); setSearch(searchInput.trim()); setTrialCode(trialCodeInput.trim()); setPage(1); }}
            >
              <Input placeholder="Search code prefix (literal)..." value={searchInput} onChange={(e) => setSearchInput(e.target.value)} className="flex-1" aria-label="Search studies" />
              <Input placeholder="Filter by trial code (exact)..." value={trialCodeInput} onChange={(e) => setTrialCodeInput(e.target.value)} className="flex-1" aria-label="Filter by trial code" />
              <Button type="submit" variant="outline">Apply</Button>
              {(search || trialCode) && (
                <Button type="button" variant="ghost" onClick={() => { setSearch(''); setTrialCode(''); setSearchInput(''); setTrialCodeInput(''); setPage(1); }}>Clear</Button>
              )}
            </form>
            <p className="mt-2 text-xs text-muted-foreground">Contract surface only: literal-prefix search + exact trialCode. No location/season filter exists.</p>
          </div>
          {studiesQuery.isLoading ? (
            <div className="p-6 space-y-4"><Skeleton className="h-12 w-full" /><Skeleton className="h-12 w-full" /><Skeleton className="h-12 w-full" /></div>
          ) : studiesQuery.isError ? (
            <div className="p-12 text-center space-y-3">
              <div className="text-6xl">⚠️</div>
              <h3 className="text-lg font-semibold text-red-600">Error Loading Studies</h3>
              <p className="text-sm text-muted-foreground">{formatTrialApiError(studiesQuery.error)}</p>
              {studiesQuery.error instanceof TrialApiError && (
                <div className="flex flex-wrap gap-2 justify-center"><Badge variant="outline">code: {(studiesQuery.error as TrialApiError).code}</Badge><Badge variant="outline">status: {(studiesQuery.error as TrialApiError).status}</Badge></div>
              )}
              <Button variant="outline" onClick={() => studiesQuery.refetch()}><RefreshCw className="h-4 w-4 mr-2" /> Retry</Button>
            </div>
          ) : studies.length === 0 ? (
            <div className="p-12 text-center space-y-3">
              <div className="text-6xl">🧪</div>
              <h3 className="text-xl font-bold">No Studies Yet</h3>
              <p className="text-muted-foreground">Bind an existing trial + location + season above. {(search || trialCode) && 'Filters matched 0 rows — trialCode is exact in-tenant.'}</p>
              <Button variant="outline" asChild><Link to="/trial-setup">Go to Setup</Link></Button>
            </div>
          ) : (
            <>
              <div className="overflow-x-auto">
                <table className="w-full" style={{ minWidth: '900px' }}>
                  <thead className="bg-muted/50 border-b">
                    <tr>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Code</th>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Name</th>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Trial</th>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Location</th>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Season</th>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Layout Refs</th>
                      <th className="px-4 py-3 text-right text-xs font-medium text-muted-foreground uppercase">Units</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y">
                    {studies.map((s) => (
                      <tr key={s.publicId} className="hover:bg-muted/30">
                        <td className="px-4 py-3 font-mono font-medium">{s.code} {s.replayed && <Badge variant="secondary" className="ml-2">replayed</Badge>}</td>
                        <td className="px-4 py-3 text-sm">{s.name}</td>
                        <td className="px-4 py-3 text-xs font-mono truncate max-w-[140px]" title={s.trialId}>{s.trialId.slice(0, 8)}…</td>
                        <td className="px-4 py-3 text-xs font-mono truncate max-w-[140px]" title={s.locationId}>{s.locationId.slice(0, 8)}…</td>
                        <td className="px-4 py-3 text-xs font-mono truncate max-w-[140px]" title={s.seasonId}>{s.seasonId.slice(0, 8)}…</td>
                        <td className="px-4 py-3 text-xs font-mono truncate max-w-[160px]" title={s.layoutRefs.join(', ')}>{s.layoutRefs.join(', ') || '-'}</td>
                        <td className="px-4 py-3 text-right whitespace-nowrap">
                          <Button variant="link" size="sm" asChild>
                            <Link to={`/observationunits?studyRef=${encodeURIComponent(s.publicId)}`}>Units</Link>
                          </Button>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
              <div className="px-6 py-4 border-t flex items-center justify-between">
                <div className="text-sm text-muted-foreground">Page {page} of {totalPages} ({total} total) — ordered by code</div>
                <div className="flex gap-2">
                  <Button variant="outline" size="sm" onClick={() => setPage((p) => Math.max(1, p - 1))} disabled={page === 1}>Previous</Button>
                  <Button variant="outline" size="sm" onClick={() => setPage((p) => p + 1)} disabled={page >= totalPages}>Next</Button>
                </div>
              </div>
            </>
          )}
        </CardContent>
      </Card>

      <Card><CardContent className="p-4 text-xs text-muted-foreground">Contract: POST /api/v2/trials/studies (code, name, trialId + locationId + seasonId UUIDs gated, studyType ≤64, description ≤1000, layoutRefs ≤16 plain strings ≤128, idempotencyKey, publicId UUIDv7). GET filters: search literal prefix, trialCode exact in-tenant. Errors: 409 idempotency_conflict, 422 invalid_input (missing ref, bad UUID/code, duplicate code, layoutRefs over bound), 401/403/429 as above.</CardContent></Card>
    </div>
  );
}
