/**
 * Variables — composed trait×method×scale definitions.
 * Frozen contract: `cell-shard-backend/boundary-ontology/openapi/ontology-v1.json`.
 * A variable binds one in-tenant trait, method, and scale — all three refs
 * are existence-gated, stored opaque, never joined. Status omitted means
 * `active` by documented cell default. This page speaks only the ontology
 * boundary (no BrAPI, no apiClient).
 */
import { useState } from 'react';
import { StandardVariableForm } from '../components/StandardVariableForm';
import { readNavParam } from '@/shared/lib/nav-params';
import { readTDVariableCandidate } from '../../data/traitDictionaryCandidate';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Link, useLocation, useSearchParams } from 'react-router-dom';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Badge } from '@/components/ui/badge';
import { CopyButton } from '@/components/ui/copy-button';
import { Skeleton } from '@/components/ui/skeleton';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { RefreshCw } from 'lucide-react';
import { toast } from 'sonner';
import {
  OntologyApiError,
  VARIABLE_STATUSES,
  createOntologyVariable,
  formatOntologyApiError,
  getOntologyVariable,
  isRetryableOntologyError,
  listOntologyMethods,
  listOntologyScales,
  listOntologyTraits,
  listOntologyVariables,
} from '@/capabilities/plant-breeding/phenotyping/data/ontologyVariables';

export function Variables() {
  const candidate = readTDVariableCandidate(useLocation().state);
  const [saved, setSaved] = useState(false);
  if (!candidate) return <OntologyVariables />;
  return <div className="mx-auto max-w-3xl space-y-4">
    <Card>
      <CardHeader>
        <CardTitle>Review Trait Dictionary candidate</CardTitle>
        <CardDescription>Worksheet row {candidate.row} · {candidate.code}</CardDescription>
      </CardHeader>
      <CardContent className="space-y-4">
        <p>Expected trait: {candidate.traitName}. Method: {candidate.methodName} ({candidate.methodClass}). Scale: {candidate.scaleName} ({candidate.scaleClass}).</p>
        {saved ? <div role="status" className="space-y-3">
          <p>Variable recorded. Open the study’s Field tab to link the variable to a field trait and record measurements.</p>
          <Button asChild><Link to="/studies">Choose a study for observation collection</Link></Button>
        </div> : <StandardVariableForm
          initialName={`${candidate.code} — ${candidate.name}`.slice(0, 128)}
          reviewLabel="I reviewed the source row and verified the selected trait, method and scale correspond to its intended measurement."
          onSaved={() => setSaved(true)}
        />}
        <Button variant="outline" asChild><Link to="/variables/td-preview">Back to Trait Dictionary</Link></Button>
      </CardContent>
    </Card>
  </div>;
}

function OntologyVariables() {
  const queryClient = useQueryClient();
  const [code, setCode] = useState('');
  const [name, setName] = useState('');
  const [traitId, setTraitId] = useState('');
  const [methodId, setMethodId] = useState('');
  const [scaleId, setScaleId] = useState('');
  const [growthStage, setGrowthStage] = useState('');
  const [status, setStatus] = useState('');
  const [success, setSuccess] = useState<{ publicId: string; code: string; replayed: boolean } | null>(null);

  const [searchParams] = useSearchParams();
  const [navParams] = useState(() => new URLSearchParams(searchParams.toString()));
  const [search, setSearch] = useState(() => readNavParam(navParams, 'search'));
  const [traitCode, setTraitCode] = useState(() => readNavParam(navParams, 'traitCode'));
  const [searchInput, setSearchInput] = useState(() => readNavParam(navParams, 'search'));
  const [traitCodeInput, setTraitCodeInput] = useState(() => readNavParam(navParams, 'traitCode'));
  const [page, setPage] = useState(1);
  const [detailId, setDetailId] = useState<string | null>(null);
  const pageSize = 50;

  const traitsQuery = useQuery({ queryKey: ['ontology-traits-for-variable'], queryFn: () => listOntologyTraits({ page: 1, pageSize: 100 }) });
  const methodsQuery = useQuery({ queryKey: ['ontology-methods-for-variable'], queryFn: () => listOntologyMethods({ page: 1, pageSize: 100 }) });
  const scalesQuery = useQuery({ queryKey: ['ontology-scales-for-variable'], queryFn: () => listOntologyScales({ page: 1, pageSize: 100 }) });
  const traits = traitsQuery.data?.data ?? [];
  const methods = methodsQuery.data?.data ?? [];
  const scales = scalesQuery.data?.data ?? [];

  const variablesQuery = useQuery({
    queryKey: ['ontology-variables', search, traitCode, page],
    queryFn: () => listOntologyVariables({
      search: search || undefined,
      traitCode: traitCode || undefined,
      page,
      pageSize,
    }),
  });
  const variables = variablesQuery.data?.data ?? [];
  const total = variablesQuery.data?.pagination?.total ?? 0;
  const totalPages = Math.max(1, Math.ceil(total / pageSize));

  const detailQuery = useQuery({
    queryKey: ['ontology-variable', detailId],
    queryFn: () => getOntologyVariable(detailId!),
    enabled: !!detailId,
  });

  const mutation = useMutation({
    mutationFn: () => createOntologyVariable({
      code, name, traitId, methodId, scaleId,
      growthStage: growthStage || undefined,
      status: status || undefined,
    }),
    retry: (count, err) => isRetryableOntologyError(err) && count < 2,
    onSuccess: (res) => {
      setSuccess({ publicId: res.publicId, code: res.code, replayed: res.replayed });
      toast.success(res.replayed ? `Variable replayed: ${res.publicId}` : `Variable recorded: ${res.code}`);
      queryClient.invalidateQueries({ queryKey: ['ontology-variables'] });
      setDetailId(res.publicId);
    },
    onError: (err: unknown) => toast.error(formatOntologyApiError(err)),
  });

  const canSubmit =
    code.trim().length > 0 &&
    name.trim().length > 0 &&
    traitId.trim().length > 0 &&
    methodId.trim().length > 0 &&
    scaleId.trim().length > 0;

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

  const errorDetail = (err: unknown) => {
    if (err instanceof OntologyApiError) {
      switch (err.code) {
        case 'idempotency_conflict': return 'Same idempotency key with different payload (409 — not replayable).';
        case 'invalid_input':
          return 'Invalid input — one of: duplicate code (422, unique per tenant per kind), bad code charset, unknown traitId/methodId/scaleId (each must exist in your tenant), or off-vocabulary status.';
        case 'tenant_scope': return 'A referenced component does not exist in your tenant scope.';
        case 'unauthorized': return '401 — missing/invalid OIDC bearer or dev headers.';
        case 'rate_limited': return '429 — identity rate budget exhausted.';
        case 'not_ready': return '503 not_ready — store unavailable.';
        default: return formatOntologyApiError(err);
      }
    }
    return err instanceof Error ? err.message : 'Failed to record variable.';
  };

  return (
    <div className="max-w-5xl mx-auto space-y-6 animate-fade-in">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-2xl lg:text-3xl font-bold">Variables</h1>
          <p className="text-muted-foreground mt-1">Trait × method × scale — all three gated, all three opaque</p>
        </div>
        <div className="flex flex-wrap gap-2">
          <Button variant="outline" asChild><Link to="/variables/td-preview">Check Trait Dictionary</Link></Button>
          <Button variant="outline" asChild><Link to="/variables/setup">← Setup</Link></Button>
        </div>
      </div>

      <Card>
        <CardHeader>
          <CardTitle>Record Variable</CardTitle>
          <CardDescription>Status omitted means active by documented cell default — not a workflow, just the default.</CardDescription>
        </CardHeader>
        <CardContent className="space-y-4">
          <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
            <div className="space-y-2">
              <Label htmlFor="variable-code">Code *</Label>
              <Input id="variable-code" value={code} onChange={(e) => setCode(e.target.value)} placeholder="HT_RULER_CM" className="font-mono" />
            </div>
            <div className="space-y-2">
              <Label htmlFor="variable-name">Name *</Label>
              <Input id="variable-name" value={name} onChange={(e) => setName(e.target.value)} placeholder="Plant height by ruler in cm" />
            </div>
          </div>

          {refSelect('Trait', traitId, setTraitId, traits, traitsQuery.isLoading, 'No traits in this tenant yet — record one in Setup first. Unknown traitId will be denied 422.')}
          {refSelect('Method', methodId, setMethodId, methods, methodsQuery.isLoading, 'No methods in this tenant yet — record one in Setup first.')}
          {refSelect('Scale', scaleId, setScaleId, scales, scalesQuery.isLoading, 'No scales in this tenant yet — record one in Setup first.')}

          <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
            <div className="space-y-2">
              <Label htmlFor="growth-stage">Growth stage</Label>
              <Input id="growth-stage" value={growthStage} onChange={(e) => setGrowthStage(e.target.value)} placeholder="Optional free text (≤64)" />
            </div>
            <div className="space-y-2">
              <Label>Status</Label>
              <Select value={status} onValueChange={(v) => setStatus(v === '__default' ? '' : v)}>
                <SelectTrigger><SelectValue placeholder="active (cell default)" /></SelectTrigger>
                <SelectContent>
                  <SelectItem value="__default">active (cell default)</SelectItem>
                  {VARIABLE_STATUSES.map((s) => (
                    <SelectItem key={s.code} value={s.code}>{s.code} — {s.label}</SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>
          </div>

          <div className="flex gap-4">
            <Button onClick={() => mutation.mutate()} disabled={!canSubmit || mutation.isPending} className="flex-1">
              {mutation.isPending ? 'Recording...' : 'Record Variable'}
            </Button>
            <Button variant="outline" onClick={() => { setCode(''); setName(''); setSuccess(null); setDetailId(null); }}>Reset</Button>
          </div>

          {!canSubmit && <p className="text-xs text-muted-foreground">Required: code, name, traitId + methodId + scaleId (all existing in tenant).</p>}
          {mutation.isPending && <p className="text-sm text-muted-foreground animate-pulse" aria-live="polite">Loading — registering variable via Rust gateway...</p>}

          {mutation.isError && (
            <div className="rounded-lg border border-red-200 bg-red-50 p-4 text-red-900 dark:border-red-900/40 dark:bg-red-950/40 dark:text-red-100" role="alert">
              <p className="font-medium">{errorDetail(mutation.error)}</p>
              {mutation.error instanceof OntologyApiError && (
                <div className="mt-2 flex flex-wrap gap-2">
                  <Badge variant="outline">code: {(mutation.error as OntologyApiError).code}</Badge>
                  <Badge variant="outline">status: {(mutation.error as OntologyApiError).status}</Badge>
                  {(mutation.error as OntologyApiError).code === 'invalid_input' && <Badge variant="outline">422 — missing component, bad UUID/code, duplicate code, or off-vocabulary status</Badge>}
                  {(mutation.error as OntologyApiError).code === 'idempotency_conflict' && <Badge variant="outline">409 — fresh key required</Badge>}
                </div>
              )}
              <p className="mt-2 text-xs">Each unknown component (trait, method, scale) is denied independently as 422 invalid_input — cross-tenant refs never satisfy the gate.</p>
            </div>
          )}

          {mutation.isSuccess && success && (
            <div className="rounded-lg border border-emerald-200 bg-emerald-50 p-4 text-emerald-900 dark:border-emerald-900/40 dark:bg-emerald-950/40 dark:text-emerald-100" role="status">
              <div className="flex flex-wrap items-center gap-2">
                <Badge className="bg-emerald-600 text-white">{success.replayed ? 'Replayed' : 'Recorded'}</Badge>
                <span className="font-mono text-sm">{success.code} → {success.publicId}</span>
                {success.replayed && <Badge variant="secondary">replayed — no second audit row</Badge>}
              </div>
              <p className="mt-2 text-xs">One atomic commit. This publicId is now usable as the opaque <span className="font-mono">variableRef</span> on phenotype observations — cited verbatim, never resolved.</p>
              <div className="mt-3">
                <Button size="sm" variant="outline" asChild>
                  <Link to="/observations/collect"
                    state={{ origin: 'recorded-ontology-variable', publicId: success.publicId, code: success.code }}>
                    Collect an observation using this variable
                  </Link>
                </Button>
              </div>
            </div>
          )}

          {success === null && !mutation.isPending && !mutation.isError && (
            <div className="rounded-lg border border-dashed p-4 text-center text-sm text-muted-foreground">Empty before first submit — complete Setup sections 1–3, then bind them here. The cell fails closed on any 409/422/401/403/429 without advancing storage.</div>
          )}
        </CardContent>
      </Card>

      <Card>
        <CardHeader><CardTitle>Variables — page {page} of {totalPages} ({total} total)</CardTitle></CardHeader>
        <CardContent className="p-0">
          <div className="p-4 border-b">
            <form
              className="flex flex-col sm:flex-row gap-3"
              onSubmit={(e) => { e.preventDefault(); setSearch(searchInput.trim()); setTraitCode(traitCodeInput.trim()); setPage(1); }}
            >
              <Input placeholder="Search code prefix (literal)..." value={searchInput} onChange={(e) => setSearchInput(e.target.value)} className="flex-1" aria-label="Search variables" />
              <Input placeholder="Filter by trait code (exact)..." value={traitCodeInput} onChange={(e) => setTraitCodeInput(e.target.value)} className="flex-1" aria-label="Filter by trait code" />
              <Button type="submit" variant="outline">Apply</Button>
              {(search || traitCode) && (
                <Button type="button" variant="ghost" onClick={() => { setSearch(''); setTraitCode(''); setSearchInput(''); setTraitCodeInput(''); setPage(1); }}>Clear</Button>
              )}
            </form>
            <p className="mt-2 text-xs text-muted-foreground">Contract surface only: literal-prefix search + exact traitCode. No method/scale filter exists.</p>
          </div>
          {variablesQuery.isLoading ? (
            <div className="p-6 space-y-4"><Skeleton className="h-12 w-full" /><Skeleton className="h-12 w-full" /><Skeleton className="h-12 w-full" /></div>
          ) : variablesQuery.isError ? (
            <div className="p-12 text-center space-y-3">
              <div className="text-6xl">⚠️</div>
              <h3 className="text-lg font-semibold text-red-600">Error Loading Variables</h3>
              <p className="text-sm text-muted-foreground">{formatOntologyApiError(variablesQuery.error)}</p>
              {variablesQuery.error instanceof OntologyApiError && (
                <div className="flex flex-wrap gap-2 justify-center"><Badge variant="outline">code: {(variablesQuery.error as OntologyApiError).code}</Badge><Badge variant="outline">status: {(variablesQuery.error as OntologyApiError).status}</Badge></div>
              )}
              <Button variant="outline" onClick={() => variablesQuery.refetch()}><RefreshCw className="h-4 w-4 mr-2" /> Retry</Button>
            </div>
          ) : variables.length === 0 ? (
            <div className="p-12 text-center space-y-3">
              <div className="text-6xl">🧬</div>
              <h3 className="text-xl font-bold">No Variables Yet</h3>
              <p className="text-muted-foreground">Bind an existing trait + method + scale above. {(search || traitCode) && 'Filters matched 0 rows — traitCode is exact in-tenant.'}</p>
            </div>
          ) : (
            <>
              <div className="overflow-x-auto">
                <table className="w-full" style={{ minWidth: '800px' }}>
                  <thead className="bg-muted/50 border-b">
                    <tr>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Code</th>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Name</th>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Status</th>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Public ID</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y">
                    {variables.map((v) => (
                      <tr key={v.publicId} className="hover:bg-muted/30 cursor-pointer" onClick={() => setDetailId(v.publicId)}>
                        <td className="px-4 py-3 font-mono font-medium">{v.code} {v.replayed && <Badge variant="secondary" className="ml-2">replayed</Badge>}</td>
                        <td className="px-4 py-3 text-sm">{v.name}</td>
                        <td className="px-4 py-3"><Badge variant="outline">{v.status}</Badge></td>
                        <td className="px-4 py-3 text-xs font-mono truncate max-w-[160px]" title={v.publicId}>{v.publicId.slice(0, 8)}…</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
              <div className="px-6 py-4 border-t flex items-center justify-between">
                <div className="text-sm text-muted-foreground">Page {page} of {totalPages} ({total} total) — ordered by code; click a row for detail</div>
                <div className="flex gap-2">
                  <Button variant="outline" size="sm" onClick={() => setPage((p) => Math.max(1, p - 1))} disabled={page === 1}>Previous</Button>
                  <Button variant="outline" size="sm" onClick={() => setPage((p) => p + 1)} disabled={page >= totalPages}>Next</Button>
                </div>
              </div>
            </>
          )}
        </CardContent>
      </Card>

      {detailId && (
        <Card>
          <CardHeader>
            <div className="flex items-center justify-between">
              <CardTitle>Variable Detail</CardTitle>
              <Button variant="ghost" size="sm" onClick={() => setDetailId(null)}>Close</Button>
            </div>
          </CardHeader>
          <CardContent>
            {detailQuery.isLoading ? (<div className="space-y-2"><Skeleton className="h-8 w-full" /><Skeleton className="h-8 w-full" /></div>)
              : detailQuery.isError ? (
                <div className="space-y-2">
                  <p className="text-sm text-red-600">{formatOntologyApiError(detailQuery.error)}</p>
                  <Button size="sm" variant="outline" onClick={() => detailQuery.refetch()}>Retry</Button>
                </div>
              ) : detailQuery.data ? (
                <dl className="grid grid-cols-1 md:grid-cols-2 gap-4 text-sm">
                  <div><dt className="font-semibold text-muted-foreground">Code</dt><dd className="font-mono">{detailQuery.data.code}</dd></div>
                  <div><dt className="font-semibold text-muted-foreground">Name</dt><dd>{detailQuery.data.name}</dd></div>
                  <div><dt className="font-semibold text-muted-foreground">Public ID</dt><dd className="font-mono text-xs break-all"><span className="inline-flex items-center gap-1">{detailQuery.data.publicId}<CopyButton value={detailQuery.data.publicId} label="variable public ID" /></span></dd></div>
                  <div><dt className="font-semibold text-muted-foreground">Status</dt><dd><Badge variant="outline">{detailQuery.data.status}</Badge></dd></div>
                  <div><dt className="font-semibold text-muted-foreground">Trait ref (opaque)</dt><dd className="font-mono text-xs break-all">{detailQuery.data.traitId}</dd></div>
                  <div><dt className="font-semibold text-muted-foreground">Method ref (opaque)</dt><dd className="font-mono text-xs break-all">{detailQuery.data.methodId}</dd></div>
                  <div><dt className="font-semibold text-muted-foreground">Scale ref (opaque)</dt><dd className="font-mono text-xs break-all">{detailQuery.data.scaleId}</dd></div>
                  <div><dt className="font-semibold text-muted-foreground">Growth stage</dt><dd>{detailQuery.data.growthStage ?? '-'}</dd></div>
                </dl>
              ) : null}
            <p className="mt-3 text-xs text-muted-foreground">Component refs are cited opaque — resolution across cells never happens. Copy the publicId as a phenotype observation's <span className="font-mono">variableRef</span>.</p>
          </CardContent>
        </Card>
      )}

      <Card><CardContent className="p-4 text-xs text-muted-foreground">Contract: POST /api/v2/ontology/variables (code, name, traitId + methodId + scaleId UUIDs gated, growthStage, status, idempotencyKey, publicId UUIDv7). GET filters: search literal prefix, traitCode exact. Errors: 409 idempotency_conflict, 422 invalid_input (missing component, bad UUID/code, duplicate code, off-vocabulary status), 401/403/429 as above.</CardContent></Card>
    </div>
  );
}
