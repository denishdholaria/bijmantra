/**
 * Trial Setup — cell-owned registries for program, location, season, trial.
 * Frozen contract: `cell-shard-backend/boundary-trial/openapi/trial-v1.json`.
 * This page speaks only the trial boundary (no BrAPI, no apiClient).
 * Component refs (programId on trials) are stored opaque and existence-gated
 * in-tenant, never joined or resolved. A trial spans locations and seasons
 * only through its studies — it carries neither column.
 */
import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Link } from 'react-router-dom';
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
  createTrialLocation,
  createTrialProgram,
  createTrialSeason,
  createTrialTrial,
  formatTrialApiError,
  isRetryableTrialError,
  listTrialLocations,
  listTrialPrograms,
  listTrialSeasons,
  listTrialTrials,
} from '@/capabilities/plant-breeding/trials/data/trialRecords';

interface SavedRecord {
  publicId: string;
  code: string;
  replayed: boolean;
}

function ErrorBox({ error, onRetry }: { error: unknown; onRetry: () => void }) {
  const apiError = error instanceof TrialApiError ? error : null;
  return (
    <div className="rounded-lg border border-red-200 bg-red-50 p-3 text-red-900 dark:border-red-900/40 dark:bg-red-950/40 dark:text-red-100" role="alert">
      <p className="text-sm font-medium">{formatTrialApiError(error)}</p>
      {apiError && (
        <div className="mt-2 flex flex-wrap gap-2">
          <Badge variant="outline">code: {apiError.code}</Badge>
          <Badge variant="outline">status: {apiError.status}</Badge>
          {apiError.code === 'idempotency_conflict' && <Badge variant="secondary">409 — replay requires the original payload</Badge>}
          {apiError.code === 'invalid_input' && <Badge variant="secondary">422 — bad code/field or reused code</Badge>}
          {apiError.code === 'unauthorized' && <Badge variant="secondary">401 — set VITE_DEV_* or bearer</Badge>}
          {apiError.code === 'tenant_scope' && <Badge variant="secondary">403 tenant_scope — wrong tenant</Badge>}
          {apiError.code === 'not_writer' && <Badge variant="secondary">403 not_writer — not the home writer</Badge>}
          {apiError.code === 'rate_limited' && <Badge variant="secondary">429 — identity budget</Badge>}
        </div>
      )}
      <Button size="sm" variant="outline" className="mt-2" onClick={onRetry}>
        <RefreshCw className="h-3 w-3 mr-1" /> Retry list
      </Button>
    </div>
  );
}

function SavedBanner({ saved, kind }: { saved: SavedRecord; kind: string }) {
  return (
    <div className="rounded-lg border border-emerald-200 bg-emerald-50 p-3 text-emerald-900 dark:border-emerald-900/40 dark:bg-emerald-950/40 dark:text-emerald-100" role="status">
      <div className="flex flex-wrap items-center gap-2">
        <Badge className="bg-emerald-600 text-white">{saved.replayed ? 'Replayed' : 'Recorded'}</Badge>
        <span className="font-mono text-sm">{saved.code} → {saved.publicId}</span>
        {saved.replayed && <Badge variant="secondary">replayed — no second audit row</Badge>}
      </div>
      <p className="mt-1 text-xs">One atomic commit (idempotency + {kind} row + audit). Code unique per tenant per kind.</p>
    </div>
  );
}

function useRegistrySection() {
  const queryClient = useQueryClient();
  return { queryClient };
}

export function TrialSetup() {
  const { queryClient } = useRegistrySection();

  // ── Programs ──
  const [programCode, setProgramCode] = useState('');
  const [programName, setProgramName] = useState('');
  const [programObjective, setProgramObjective] = useState('');
  const [programLead, setProgramLead] = useState('');
  const [savedProgram, setSavedProgram] = useState<SavedRecord | null>(null);
  const programsQuery = useQuery({
    queryKey: ['trial-programs'],
    queryFn: () => listTrialPrograms({ page: 1, pageSize: 20 }),
  });
  const programMutation = useMutation({
    mutationFn: () => createTrialProgram({ code: programCode, name: programName, objective: programObjective || undefined, leadPerson: programLead || undefined }),
    retry: (count, err) => isRetryableTrialError(err) && count < 2,
    onSuccess: (res) => {
      setSavedProgram({ publicId: res.publicId, code: res.code, replayed: res.replayed });
      toast.success(res.replayed ? `Program replayed: ${res.publicId}` : `Program recorded: ${res.code}`);
      queryClient.invalidateQueries({ queryKey: ['trial-programs'] });
      queryClient.invalidateQueries({ queryKey: ['trial-programs-for-trial'] });
      setProgramCode(''); setProgramName(''); setProgramObjective(''); setProgramLead('');
    },
    onError: (err: unknown) => toast.error(formatTrialApiError(err)),
  });

  // ── Locations ──
  const [locationCode, setLocationCode] = useState('');
  const [locationName, setLocationName] = useState('');
  const [locationType, setLocationType] = useState('');
  const [countryCode, setCountryCode] = useState('');
  const [savedLocation, setSavedLocation] = useState<SavedRecord | null>(null);
  const locationsQuery = useQuery({
    queryKey: ['trial-locations'],
    queryFn: () => listTrialLocations({ page: 1, pageSize: 20 }),
  });
  const locationMutation = useMutation({
    mutationFn: () => createTrialLocation({ code: locationCode, name: locationName, locationType: locationType || undefined, countryCode: countryCode || undefined }),
    retry: (count, err) => isRetryableTrialError(err) && count < 2,
    onSuccess: (res) => {
      setSavedLocation({ publicId: res.publicId, code: res.code, replayed: res.replayed });
      toast.success(res.replayed ? `Location replayed: ${res.publicId}` : `Location recorded: ${res.code}`);
      queryClient.invalidateQueries({ queryKey: ['trial-locations'] });
      setLocationCode(''); setLocationName(''); setLocationType(''); setCountryCode('');
    },
    onError: (err: unknown) => toast.error(formatTrialApiError(err)),
  });

  // ── Seasons ──
  const [seasonCode, setSeasonCode] = useState('');
  const [seasonName, setSeasonName] = useState('');
  const [seasonYear, setSeasonYear] = useState('');
  const [savedSeason, setSavedSeason] = useState<SavedRecord | null>(null);
  const seasonsQuery = useQuery({
    queryKey: ['trial-seasons'],
    queryFn: () => listTrialSeasons({ page: 1, pageSize: 20 }),
  });
  const seasonMutation = useMutation({
    mutationFn: () => {
      const year = seasonYear.trim() === '' ? undefined : Number(seasonYear);
      if (year !== undefined && (!Number.isInteger(year) || year < 1900 || year > 2100)) {
        throw new TrialApiError('invalid_input', 'Year must be an integer 1900..2100.', 422);
      }
      return createTrialSeason({ code: seasonCode, name: seasonName, year });
    },
    retry: (count, err) => isRetryableTrialError(err) && count < 2,
    onSuccess: (res) => {
      setSavedSeason({ publicId: res.publicId, code: res.code, replayed: res.replayed });
      toast.success(res.replayed ? `Season replayed: ${res.publicId}` : `Season recorded: ${res.code}`);
      queryClient.invalidateQueries({ queryKey: ['trial-seasons'] });
      setSeasonCode(''); setSeasonName(''); setSeasonYear('');
    },
    onError: (err: unknown) => toast.error(formatTrialApiError(err)),
  });

  // ── Trials (programId gated) ──
  const [trialCode, setTrialCode] = useState('');
  const [trialName, setTrialName] = useState('');
  const [programId, setProgramId] = useState('');
  const [trialDescription, setTrialDescription] = useState('');
  const [savedTrial, setSavedTrial] = useState<SavedRecord | null>(null);
  const programsForTrialQuery = useQuery({
    queryKey: ['trial-programs-for-trial'],
    queryFn: () => listTrialPrograms({ page: 1, pageSize: 100 }),
  });
  const trialsQuery = useQuery({
    queryKey: ['trial-trials'],
    queryFn: () => listTrialTrials({ page: 1, pageSize: 20 }),
  });
  const trialMutation = useMutation({
    mutationFn: () => createTrialTrial({ code: trialCode, name: trialName, programId, description: trialDescription || undefined }),
    retry: (count, err) => isRetryableTrialError(err) && count < 2,
    onSuccess: (res) => {
      setSavedTrial({ publicId: res.publicId, code: res.code, replayed: res.replayed });
      toast.success(res.replayed ? `Trial replayed: ${res.publicId}` : `Trial recorded: ${res.code}`);
      queryClient.invalidateQueries({ queryKey: ['trial-trials'] });
      setTrialCode(''); setTrialName(''); setTrialDescription('');
    },
    onError: (err: unknown) => toast.error(formatTrialApiError(err)),
  });
  const programOptions = programsForTrialQuery.data?.data ?? [];

  return (
    <div className="max-w-5xl mx-auto space-y-6 animate-fade-in">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-2xl lg:text-3xl font-bold">Trial Setup</h1>
          <p className="text-muted-foreground mt-1">Program → location + season + trial. Codes unique per tenant per kind, append-only, refs opaque and gated.</p>
        </div>
        <Button variant="outline" asChild><Link to="/trial-studies">Studies →</Link></Button>
      </div>

      {/* ── Program ── */}
      <Card>
        <CardHeader>
          <CardTitle>1. Program</CardTitle>
          <CardDescription>Root record — no refs. Required before any trial.</CardDescription>
        </CardHeader>
        <CardContent className="space-y-4">
          <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
            <div className="space-y-2"><Label htmlFor="program-code">Code *</Label><Input id="program-code" value={programCode} onChange={(e) => setProgramCode(e.target.value)} placeholder="RABI-2024" /></div>
            <div className="space-y-2"><Label htmlFor="program-name">Name *</Label><Input id="program-name" value={programName} onChange={(e) => setProgramName(e.target.value)} placeholder="Rainfed Rice Program" /></div>
            <div className="space-y-2"><Label htmlFor="program-objective">Objective</Label><Input id="program-objective" value={programObjective} onChange={(e) => setProgramObjective(e.target.value)} placeholder="Drought tolerance (≤1000)" /></div>
            <div className="space-y-2"><Label htmlFor="program-lead">Lead person</Label><Input id="program-lead" value={programLead} onChange={(e) => setProgramLead(e.target.value)} placeholder="Name only — identity lives elsewhere (≤128)" /></div>
          </div>
          <Button onClick={() => programMutation.mutate()} disabled={!programCode.trim() || !programName.trim() || programMutation.isPending}>
            {programMutation.isPending ? 'Recording...' : 'Record Program'}
          </Button>
          {programMutation.isPending && <p className="text-sm text-muted-foreground animate-pulse" aria-live="polite">Loading — registering program...</p>}
          {programMutation.isError && <ErrorBox error={programMutation.error} onRetry={() => programsQuery.refetch()} />}
          {savedProgram && !programMutation.isPending && !programMutation.isError && <SavedBanner saved={savedProgram} kind="program" />}
          <div className="border-t pt-3">
            {programsQuery.isLoading ? (<div className="space-y-2"><Skeleton className="h-8 w-full" /><Skeleton className="h-8 w-full" /></div>)
              : programsQuery.isError ? (<ErrorBox error={programsQuery.error} onRetry={() => programsQuery.refetch()} />)
              : (programsQuery.data?.data.length ?? 0) === 0 ? (<p className="text-sm text-muted-foreground text-center py-4">Empty — no programs in this tenant yet. Record the first one above.</p>)
              : (<div className="space-y-1 max-h-48 overflow-y-auto">{programsQuery.data?.data.map((p) => (
                <div key={p.publicId} className="flex items-center gap-3 p-2 bg-muted rounded text-sm">
                  <span className="font-mono font-medium">{p.code}</span><span className="truncate">{p.name}</span>
                  {p.replayed && <Badge variant="secondary">replayed</Badge>}
                  <span className="ml-auto font-mono text-xs text-muted-foreground truncate max-w-[140px]" title={p.publicId}>{p.publicId.slice(0, 8)}…</span>
                </div>))}<p className="text-xs text-muted-foreground">Showing {programsQuery.data?.data.length} of {programsQuery.data?.pagination.total} — byte/codepoint order.</p></div>)}
          </div>
        </CardContent>
      </Card>

      {/* ── Location ── */}
      <Card>
        <CardHeader>
          <CardTitle>2. Location</CardTitle>
          <CardDescription>Named place. Coordinates are deferred to the layout slice — only type + ISO3 country here.</CardDescription>
        </CardHeader>
        <CardContent className="space-y-4">
          <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
            <div className="space-y-2"><Label htmlFor="location-code">Code *</Label><Input id="location-code" value={locationCode} onChange={(e) => setLocationCode(e.target.value)} placeholder="HYD" /></div>
            <div className="space-y-2"><Label htmlFor="location-name">Name *</Label><Input id="location-name" value={locationName} onChange={(e) => setLocationName(e.target.value)} placeholder="Hyderabad Station" /></div>
            <div className="space-y-2"><Label htmlFor="location-type">Type</Label><Input id="location-type" value={locationType} onChange={(e) => setLocationType(e.target.value)} placeholder="research station (≤64)" /></div>
            <div className="space-y-2"><Label htmlFor="country-code">Country (ISO3)</Label><Input id="country-code" value={countryCode} onChange={(e) => setCountryCode(e.target.value.toUpperCase())} placeholder="IND" maxLength={3} className="font-mono" /></div>
          </div>
          <Button onClick={() => locationMutation.mutate()} disabled={!locationCode.trim() || !locationName.trim() || locationMutation.isPending}>
            {locationMutation.isPending ? 'Recording...' : 'Record Location'}
          </Button>
          {locationMutation.isPending && <p className="text-sm text-muted-foreground animate-pulse" aria-live="polite">Loading — registering location...</p>}
          {locationMutation.isError && <ErrorBox error={locationMutation.error} onRetry={() => locationsQuery.refetch()} />}
          {savedLocation && !locationMutation.isPending && !locationMutation.isError && <SavedBanner saved={savedLocation} kind="location" />}
          <div className="border-t pt-3">
            {locationsQuery.isLoading ? (<div className="space-y-2"><Skeleton className="h-8 w-full" /><Skeleton className="h-8 w-full" /></div>)
              : locationsQuery.isError ? (<ErrorBox error={locationsQuery.error} onRetry={() => locationsQuery.refetch()} />)
              : (locationsQuery.data?.data.length ?? 0) === 0 ? (<p className="text-sm text-muted-foreground text-center py-4">Empty — no locations in this tenant yet.</p>)
              : (<div className="space-y-1 max-h-48 overflow-y-auto">{locationsQuery.data?.data.map((l) => (
                <div key={l.publicId} className="flex items-center gap-3 p-2 bg-muted rounded text-sm">
                  <span className="font-mono font-medium">{l.code}</span><span className="truncate">{l.name}</span>
                  {l.countryCode && <Badge variant="outline" className="font-mono">{l.countryCode}</Badge>}
                  {l.replayed && <Badge variant="secondary">replayed</Badge>}
                  <span className="ml-auto font-mono text-xs text-muted-foreground truncate max-w-[140px]" title={l.publicId}>{l.publicId.slice(0, 8)}…</span>
                </div>))}</div>)}
          </div>
        </CardContent>
      </Card>

      {/* ── Season ── */}
      <Card>
        <CardHeader>
          <CardTitle>3. Season</CardTitle>
          <CardDescription>Temporal identity lives here — year only, no start/end dates (deferred).</CardDescription>
        </CardHeader>
        <CardContent className="space-y-4">
          <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
            <div className="space-y-2"><Label htmlFor="season-code">Code *</Label><Input id="season-code" value={seasonCode} onChange={(e) => setSeasonCode(e.target.value)} placeholder="K24" /></div>
            <div className="space-y-2"><Label htmlFor="season-name">Name *</Label><Input id="season-name" value={seasonName} onChange={(e) => setSeasonName(e.target.value)} placeholder="Kharif 2024" /></div>
            <div className="space-y-2"><Label htmlFor="season-year">Year</Label><Input id="season-year" inputMode="numeric" value={seasonYear} onChange={(e) => setSeasonYear(e.target.value)} placeholder="2024 (1900..2100)" /></div>
          </div>
          <Button onClick={() => seasonMutation.mutate()} disabled={!seasonCode.trim() || !seasonName.trim() || seasonMutation.isPending}>
            {seasonMutation.isPending ? 'Recording...' : 'Record Season'}
          </Button>
          {seasonMutation.isPending && <p className="text-sm text-muted-foreground animate-pulse" aria-live="polite">Loading — registering season...</p>}
          {seasonMutation.isError && <ErrorBox error={seasonMutation.error} onRetry={() => seasonsQuery.refetch()} />}
          {savedSeason && !seasonMutation.isPending && !seasonMutation.isError && <SavedBanner saved={savedSeason} kind="season" />}
          <div className="border-t pt-3">
            {seasonsQuery.isLoading ? (<div className="space-y-2"><Skeleton className="h-8 w-full" /><Skeleton className="h-8 w-full" /></div>)
              : seasonsQuery.isError ? (<ErrorBox error={seasonsQuery.error} onRetry={() => seasonsQuery.refetch()} />)
              : (seasonsQuery.data?.data.length ?? 0) === 0 ? (<p className="text-sm text-muted-foreground text-center py-4">Empty — no seasons in this tenant yet.</p>)
              : (<div className="space-y-1 max-h-48 overflow-y-auto">{seasonsQuery.data?.data.map((s) => (
                <div key={s.publicId} className="flex items-center gap-3 p-2 bg-muted rounded text-sm">
                  <span className="font-mono font-medium">{s.code}</span><span className="truncate">{s.name}</span>
                  {s.year !== undefined && <Badge variant="outline" className="font-mono">{s.year}</Badge>}
                  {s.replayed && <Badge variant="secondary">replayed</Badge>}
                  <span className="ml-auto font-mono text-xs text-muted-foreground truncate max-w-[140px]" title={s.publicId}>{s.publicId.slice(0, 8)}…</span>
                </div>))}</div>)}
          </div>
        </CardContent>
      </Card>

      {/* ── Trial (programId gated) ── */}
      <Card>
        <CardHeader>
          <CardTitle>4. Trial</CardTitle>
          <CardDescription>Program ref must exist in-tenant — existence gate, never joined. No location/season columns here.</CardDescription>
        </CardHeader>
        <CardContent className="space-y-4">
          <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
            <div className="space-y-2"><Label htmlFor="trial-code">Code *</Label><Input id="trial-code" value={trialCode} onChange={(e) => setTrialCode(e.target.value)} placeholder="T24" /></div>
            <div className="space-y-2"><Label htmlFor="trial-name">Name *</Label><Input id="trial-name" value={trialName} onChange={(e) => setTrialName(e.target.value)} placeholder="Drought trial 2024" /></div>
          </div>
          <div className="space-y-2">
            <Label>Program * (must exist in tenant)</Label>
            <Select value={programId} onValueChange={setProgramId}>
              <SelectTrigger><SelectValue placeholder={programsForTrialQuery.isLoading ? 'Loading programs...' : 'Select program'} /></SelectTrigger>
              <SelectContent>
                {programOptions.map((p) => (
                  <SelectItem key={p.publicId} value={p.publicId}>{p.code} — {p.name}</SelectItem>
                ))}
              </SelectContent>
            </Select>
            <Input value={programId} onChange={(e) => setProgramId(e.target.value)} placeholder="…or paste program publicId UUIDv7" className="font-mono text-xs mt-2" aria-label="Program id UUID" />
            {programOptions.length === 0 && !programsForTrialQuery.isLoading && <p className="text-xs text-amber-600">No programs in this tenant yet — record one in section 1 first. Unknown programId will be denied 422.</p>}
          </div>
          <div className="space-y-2"><Label htmlFor="trial-description">Description</Label><Input id="trial-description" value={trialDescription} onChange={(e) => setTrialDescription(e.target.value)} placeholder="Multi-location screening (≤1000)" /></div>
          <Button onClick={() => trialMutation.mutate()} disabled={!trialCode.trim() || !trialName.trim() || !programId.trim() || trialMutation.isPending}>
            {trialMutation.isPending ? 'Recording...' : 'Record Trial'}
          </Button>
          {trialMutation.isPending && <p className="text-sm text-muted-foreground animate-pulse" aria-live="polite">Loading — registering trial...</p>}
          {trialMutation.isError && (
            <div className="space-y-2">
              <ErrorBox error={trialMutation.error} onRetry={() => trialsQuery.refetch()} />
              <p className="text-xs text-muted-foreground">Unknown or cross-tenant programId is 422 invalid_input — only intra-cell existence is checked.</p>
            </div>
          )}
          {savedTrial && !trialMutation.isPending && !trialMutation.isError && <SavedBanner saved={savedTrial} kind="trial" />}
          <div className="border-t pt-3">
            {trialsQuery.isLoading ? (<div className="space-y-2"><Skeleton className="h-8 w-full" /><Skeleton className="h-8 w-full" /></div>)
              : trialsQuery.isError ? (<ErrorBox error={trialsQuery.error} onRetry={() => trialsQuery.refetch()} />)
              : (trialsQuery.data?.data.length ?? 0) === 0 ? (<p className="text-sm text-muted-foreground text-center py-4">Empty — no trials in this tenant yet.</p>)
              : (<div className="space-y-1 max-h-48 overflow-y-auto">{trialsQuery.data?.data.map((t) => (
                <div key={t.publicId} className="flex items-center gap-3 p-2 bg-muted rounded text-sm">
                  <span className="font-mono font-medium">{t.code}</span><span className="truncate">{t.name}</span>
                  {t.replayed && <Badge variant="secondary">replayed</Badge>}
                  <span className="ml-auto font-mono text-xs text-muted-foreground truncate max-w-[140px]" title={t.publicId}>{t.publicId.slice(0, 8)}…</span>
                </div>))}</div>)}
          </div>
        </CardContent>
      </Card>

      <Card><CardContent className="p-4 text-xs text-muted-foreground">States per section: loading (button disabled + pulse + skeleton list), empty (pre-list note), error with explicit 409/422/401/403/429 codes + denial echo + retry, success with replayed badge. Contract: POST /api/v2/trials/&#123;programs,locations,seasons,trials&#125; (code+name, idempotencyKey, publicId UUIDv7). GET order byte/codepoint; search literal prefix on code OR name. IdempotencyKey and publicId minted client-side UUIDv7, round-tripped verbatim.</CardContent></Card>
    </div>
  );
}
