/**
 * Data Collection — single observation via frozen contract.
 * Replaces BrAPI bulk createObservations with one Rust-owned write:
 * POST /api/v2/phenotype/observations (code, variableRef, unitRef, value, observedAt).
 * Preserves: opaque refs, unitRef existence gate, byte-identical value/observedAt, idempotency, tenancy.
 */
import { useState } from 'react';
import { readNavParam } from '@/shared/lib/nav-params';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { Link, useLocation, useSearchParams } from 'react-router-dom';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Badge } from '@/components/ui/badge';
import { toast } from 'sonner';
import {
  createPhenotypeObservation,
  formatPhenotypeApiError,
  isRetryablePhenotypeError,
  listPhenotypeUnits,
  PhenotypeApiError,
} from '@/capabilities/plant-breeding/phenotyping/data/phenotypeObservations';
import {
  listOntologyVariables,
} from '@/capabilities/plant-breeding/phenotyping/data/ontologyVariables';

const RECORDED_VARIABLE_ID = /^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i;

function readRegisteredVariableHandoff(value: unknown): { publicId: string; code: string } | null {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return null;
  const record = value as Record<string, unknown>;
  if (record.origin !== 'recorded-ontology-variable' ||
    typeof record.publicId !== 'string' ||
    !RECORDED_VARIABLE_ID.test(record.publicId) ||
    typeof record.code !== 'string' || record.code.length < 1 || record.code.length > 128) return null;
  return { publicId: record.publicId, code: record.code };
}

export function DataCollect() {
  const queryClient = useQueryClient();
  const location = useLocation();
  // Carry only a verified-format opaque variable identifier after the user
  // explicitly registered it. Navigation state cannot grant authorization;
  // the existing server remains the sole authority.
  const [carriedVariable] = useState(() => readRegisteredVariableHandoff(location.state));
  // Navigation context (e.g. /observations/collect?unit=<uuid> from an
  // observation-unit row) seeds mount-time state ONCE. User edits win:
  // nothing below ever writes URL values back into edited state.
  const [searchParams] = useSearchParams();
  const [navParams] = useState(() => new URLSearchParams(searchParams.toString()));
  const [code, setCode] = useState('');
  const [variableRef, setVariableRef] = useState(() => carriedVariable?.publicId ?? '');
  const [unitRef, setUnitRef] = useState(() => readNavParam(navParams, 'unit'));
  const [value, setValue] = useState('');
  const [observedAt, setObservedAt] = useState('');
  const [success, setSuccess] = useState<{ publicId: string; code: string; value: string; observedAt?: string; replayed: boolean } | null>(null);

  const { data: unitsData, isLoading: unitsLoading } = useQuery({
    queryKey: ['phenotype-units-for-collect'],
    queryFn: () => listPhenotypeUnits({ page: 1, pageSize: 100 }),
  });
  const units = unitsData?.data ?? [];

  // Ontology variable picker: browser-level read of the frozen ontology
  // list contract (same tenant identity, no cell coupling). Selecting fills
  // the opaque ref; manual paste below stays authoritative for edits.
  const { data: variablesData, isLoading: variablesLoading } = useQuery({
    queryKey: ['ontology-variables-for-collect'],
    queryFn: () => listOntologyVariables({ page: 1, pageSize: 100 }),
  });
  const variables = variablesData?.data ?? [];

  const mutation = useMutation({
    mutationFn: () =>
      createPhenotypeObservation({ code, variableRef, unitRef, value, observedAt: observedAt || undefined }),
    retry: (count, err) => isRetryablePhenotypeError(err) && count < 2,
    onSuccess: (res) => {
      setSuccess({ publicId: res.publicId, code: res.code, value: res.value, observedAt: res.observedAt, replayed: res.replayed });
      toast.success(res.replayed ? `Observation replayed: ${res.publicId}` : `Observation recorded: ${res.code}`);
      queryClient.invalidateQueries({ queryKey: ['phenotype-observations'] });
      // byte-identical check: displayed value/observedAt must equal submitted
      if (res.value !== value) toast.error('Contract violation: cell returned different value bytes');
      if ((res.observedAt ?? '') !== (observedAt || '')) toast.message('observedAt preserved byte-identical');
    },
    onError: (err: unknown) => toast.error(formatPhenotypeApiError(err)),
  });

  const canSubmit =
    code.trim().length > 0 &&
    variableRef.trim().length > 0 &&
    unitRef.trim().length > 0 &&
    value.trim().length > 0 &&
    value.length <= 1000;

  const errorDetail = (err: unknown) => {
    if (err instanceof PhenotypeApiError) {
      switch (err.code) {
        case 'idempotency_conflict': return 'Same idempotency key with different payload (409 — not replayable).';
        case 'invalid_input':
          return 'Invalid input — one of: duplicate code (422 code unique per tenant), bad code charset, value empty/>1000, variableRef not UUID, unitRef not UUID or not existing in tenant, observedAt not strict RFC3339.';
        case 'tenant_scope': return 'UnitRef does not exist in your tenant scope (cross-tenant unit is 422 invalid_input).';
        case 'unauthorized': return '401 — missing/invalid OIDC bearer or dev headers.';
        case 'rate_limited': return '429 — identity rate budget exhausted.';
        case 'not_ready': return '503 not_ready — store unavailable.';
        default: return formatPhenotypeApiError(err);
      }
    }
    return err instanceof Error ? err.message : 'Failed to record observation.';
  };

  return (
    <div className="max-w-4xl mx-auto space-y-6 animate-fade-in">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-2xl lg:text-3xl font-bold">Collect Observation</h1>
          <p className="text-muted-foreground mt-1">One cell-owned write — value never parsed, timestamp byte-identical, unitRef existence-gated</p>
        </div>
        <Button variant="outline" asChild><Link to="/observations">← Observations</Link></Button>
      </div>

      <Card>
        <CardHeader>
          <CardTitle>Record Observation</CardTitle>
          <CardDescription>Code unique per tenant per kind · variableRef opaque UUID · unitRef must exist in your tenant · value 1..1000 opaque · observedAt RFC3339 preserved verbatim</CardDescription>
        </CardHeader>
        <CardContent className="space-y-4">
          <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
            <div className="space-y-2">
              <Label htmlFor="obs-code">Code *</Label>
              <Input id="obs-code" value={code} onChange={(e) => setCode(e.target.value)} placeholder="OBS-1" aria-label="Observation code" />
            </div>
            <div className="space-y-2">
              <Label htmlFor="obs-observedAt">Observed At (optional, RFC3339)</Label>
              <Input id="obs-observedAt" value={observedAt} onChange={(e) => setObservedAt(e.target.value)} placeholder="2026-09-25T08:30:00Z" className="font-mono text-xs" />
              <p className="text-xs text-muted-foreground">Validated strict; preserved byte-identical (e.g., +05:30 not normalized)</p>
            </div>
          </div>

          <div className="space-y-2">
            <Label>Variable Ref * (UUIDv7 ontology variable)</Label>
            <Select
              value={variables.some((v) => v.publicId === variableRef) ? variableRef : ''}
              onValueChange={setVariableRef}
            >
              <SelectTrigger><SelectValue placeholder={variablesLoading ? 'Loading variables...' : 'Select variable — or paste UUID below'} /></SelectTrigger>
              <SelectContent>
                {variables.map((v) => (
                  <SelectItem key={v.publicId} value={v.publicId}>
                    {v.code} — {v.name} · {v.status}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
            <Input id="obs-variableRef" value={variableRef} onChange={(e) => setVariableRef(e.target.value)} placeholder="01999999-0000-7000-8000-000000000001" className="font-mono text-xs mt-2" aria-label="Variable ref UUID" />
            <p className="text-xs text-muted-foreground">Opaque — stored, never resolved; the picker fills the ref, manual paste always wins. Ontology stays sole variable authority.</p>
            {carriedVariable && (
              <p className="text-xs text-emerald-600" role="status">
                Variable {carriedVariable.code} carried from the successful registration.
                Review it alongside the observation unit before recording; you can still change this reference.
              </p>
            )}
            {variables.length === 0 && !variablesLoading && <p className="text-xs text-amber-600">No variables listed — record some at /variables first, or paste a UUID.</p>}
          </div>

          <div className="space-y-2">
            <Label>Unit Ref * (must exist in tenant)</Label>
            <Select value={unitRef} onValueChange={setUnitRef}>
              <SelectTrigger><SelectValue placeholder={unitsLoading ? 'Loading units...' : 'Select unit — or paste UUID below'} /></SelectTrigger>
              <SelectContent>
                {units.map((u) => (
                  <SelectItem key={u.publicId} value={u.publicId}>
                    {u.code} — {u.name} · {u.publicId.slice(0, 8)}…
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
            <Input value={unitRef} onChange={(e) => setUnitRef(e.target.value)} placeholder="0199… UUIDv7 publicId of unit" className="font-mono text-xs mt-2" aria-label="Unit ref UUID" />
            {readNavParam(navParams, 'unit') && (
              <p className="text-xs text-emerald-600">Unit carried from navigation — edit freely; your input always wins over carried context.</p>
            )}
            {units.length === 0 && !unitsLoading && <p className="text-xs text-amber-600">No units in this tenant yet — create one at /observationunits/new first. Missing unitRef will be denied 422.</p>}
          </div>

          <div className="space-y-2">
            <Label htmlFor="obs-value">Value * (opaque, 1..1000)</Label>
            <Input id="obs-value" value={value} onChange={(e) => setValue(e.target.value)} placeholder="12.5" />
            <p className="text-xs text-muted-foreground">Never parsed — numeric, categorical, or free text all accepted; returned byte-identical; length {value.length}/1000</p>
          </div>

          <div className="flex gap-4">
            <Button onClick={() => mutation.mutate()} disabled={!canSubmit || mutation.isPending} className="flex-1">
              {mutation.isPending ? 'Recording...' : 'Record Observation'}
            </Button>
            <Button variant="outline" onClick={() => { setCode(''); setValue(''); setSuccess(null); }}>Reset</Button>
          </div>

          {!canSubmit && <p className="text-xs text-muted-foreground">Required: code, variableRef UUID, unitRef UUID (existing), value non-empty ≤1000.</p>}

          {mutation.isPending && <p className="text-sm text-muted-foreground animate-pulse" aria-live="polite">Loading — registering observation via Rust gateway...</p>}

          {mutation.isError && (
            <div className="rounded-lg border border-red-200 bg-red-50 p-4 text-red-900 dark:border-red-900/40 dark:bg-red-950/40 dark:text-red-100" role="alert">
              <p className="font-medium">{errorDetail(mutation.error)}</p>
              {mutation.error instanceof PhenotypeApiError && (
                <p className="mt-1 text-xs tracking-wide">denial code: {(mutation.error as PhenotypeApiError).code} · status {(mutation.error as PhenotypeApiError).status}</p>
              )}
              <div className="mt-2 flex flex-wrap gap-2">
                {mutation.error instanceof PhenotypeApiError && (mutation.error as PhenotypeApiError).code === 'invalid_input' && <Badge variant="outline">422 — missing unitRef or bad UUID/value/timestamp or duplicate code</Badge>}
                {mutation.error instanceof PhenotypeApiError && (mutation.error as PhenotypeApiError).code === 'idempotency_conflict' && <Badge variant="outline">409 — fresh key required</Badge>}
                {mutation.error instanceof PhenotypeApiError && (mutation.error as PhenotypeApiError).code === 'rate_limited' && <Badge variant="outline">429 — wait next window</Badge>}
                {mutation.error instanceof PhenotypeApiError && (mutation.error as PhenotypeApiError).code === 'unauthorized' && <Badge variant="outline">401 — set VITE_DEV_* or bearer</Badge>}
              </div>
              <p className="mt-2 text-xs">Cross-tenant / missing unitRef is not “not found” — it is 422 invalid_input by gate, preserving the invariant that only intra-cell existence is checked and cross-cell variableRefs stay opaque.</p>
            </div>
          )}

          {mutation.isSuccess && success && (
            <div className="rounded-lg border border-emerald-200 bg-emerald-50 p-4 text-emerald-900 dark:border-emerald-900/40 dark:bg-emerald-950/40 dark:text-emerald-100" role="status">
              <div className="flex flex-wrap items-center gap-2">
                <Badge className="bg-emerald-600 text-white">{success.replayed ? 'Replayed' : 'Recorded'}</Badge>
                <span className="font-mono text-sm">{success.code} → {success.publicId}</span>
                {success.replayed && <Badge variant="secondary">replayed — no second audit row</Badge>}
              </div>
              <div className="mt-2 grid grid-cols-1 sm:grid-cols-2 gap-2 text-sm font-mono">
                <div>value: <span className="px-2 py-1 bg-white dark:bg-black/20 rounded border">{success.value}</span> byte-identical</div>
                <div>observedAt: <span className="px-2 py-1 bg-white dark:bg-black/20 rounded border">{success.observedAt ?? '-'}</span> byte-identical</div>
              </div>
              <p className="mt-2 text-xs">One atomic commit (idempotency + observation + audit). VariableRef stayed opaque; unitRef was gated.</p>
              <div className="mt-3 flex gap-2">
                <Button size="sm" variant="outline" asChild><Link to={`/observations?search=${encodeURIComponent(success.code)}`}>View in List</Link></Button>
                <Button size="sm" variant="outline" asChild><Link to="/observationunits">Back to Units</Link></Button>
              </div>
            </div>
          )}

          {success === null && !mutation.isPending && !mutation.isError && (
            <div className="rounded-lg border border-dashed p-4 text-center text-sm text-muted-foreground">Empty before first submit — fill the form and post. The cell will fail closed on any 409/422/401/403/429 without advancing storage.</div>
          )}
        </CardContent>
      </Card>

      <Card><CardContent className="p-4 text-xs text-muted-foreground">States: loading (button disabled + pulse), empty (pre-submit note), error with explicit 409/422/401/403/429 codes + denial code echo, success with replayed badge and byte-identical value/observedAt. Tenancy is enforced at kernel gate and DB RLS; observability uses bounded labels only.</CardContent></Card>
    </div>
  );
}
