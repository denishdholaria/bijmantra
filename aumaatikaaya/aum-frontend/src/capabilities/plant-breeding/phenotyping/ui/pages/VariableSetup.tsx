/**
 * Variable Setup — cell-owned trait, method, and scale registries.
 * Frozen contract: `cell-shard-backend/boundary-ontology/openapi/ontology-v1.json`.
 * This page speaks only the ontology boundary (no BrAPI, no apiClient).
 * A variable binds one trait, one method, and one scale — all three must
 * exist in-tenant before the variable in `/variables` can reference them.
 * Classes are free text; only scale datatype is a restricted vocabulary.
 */
import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Link, useSearchParams } from 'react-router-dom';
import { readTraitProposal } from '../../data/ontologyExplorer';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Badge } from '@/components/ui/badge';
import { Skeleton } from '@/components/ui/skeleton';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { RefreshCw } from 'lucide-react';
import { toast } from 'sonner';
import {
  OntologyApiError,
  SCALE_DATATYPES,
  createOntologyMethod,
  createOntologyScale,
  createOntologyTrait,
  formatOntologyApiError,
  isRetryableOntologyError,
  listOntologyMethods,
  listOntologyScales,
  listOntologyTraits,
} from '@/capabilities/plant-breeding/phenotyping/data/ontologyVariables';

interface SavedRecord {
  publicId: string;
  code: string;
  replayed: boolean;
}

function ErrorBox({ error, onRetry }: { error: unknown; onRetry: () => void }) {
  const apiError = error instanceof OntologyApiError ? error : null;
  return (
    <div className="rounded-lg border border-red-200 bg-red-50 p-3 text-red-900 dark:border-red-900/40 dark:bg-red-950/40 dark:text-red-100" role="alert">
      <p className="text-sm font-medium">{formatOntologyApiError(error)}</p>
      {apiError && (
        <div className="mt-2 flex flex-wrap gap-2">
          <Badge variant="outline">code: {apiError.code}</Badge>
          <Badge variant="outline">status: {apiError.status}</Badge>
          {apiError.code === 'idempotency_conflict' && <Badge variant="secondary">409 — replay requires the original payload</Badge>}
          {apiError.code === 'invalid_input' && <Badge variant="secondary">422 — bad code/field, reused code, or off-vocabulary value</Badge>}
          {apiError.code === 'unauthorized' && <Badge variant="secondary">401 — set VITE_DEV_TENANT_ID / ACTOR or Bearer</Badge>}
          {apiError.code === 'tenant_scope' && <Badge variant="secondary">403 tenant_scope — wrong tenant</Badge>}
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

export function VariableSetup() {
  const [searchParams, setSearchParams] = useSearchParams();
  const termSuggestion = readTraitProposal(searchParams);
  const queryClient = useQueryClient();
  const invalidateAll = () => {
    queryClient.invalidateQueries({ queryKey: ['ontology-traits'] });
    queryClient.invalidateQueries({ queryKey: ['ontology-methods'] });
    queryClient.invalidateQueries({ queryKey: ['ontology-scales'] });
  };

  // ── Traits ──
  const [traitCode, setTraitCode] = useState('');
  const [traitName, setTraitName] = useState(() => termSuggestion?.name ?? '');
  const [traitClass, setTraitClass] = useState('');
  const [traitDescription, setTraitDescription] = useState(() => termSuggestion
    ? `Reference candidate from ${termSuggestion.id} (${termSuggestion.release}); not a reviewed equivalence.`
    : '');
  const [traitRefs, setTraitRefs] = useState(() => termSuggestion?.id ?? '');
  const [savedTrait, setSavedTrait] = useState<SavedRecord | null>(null);
  const traitsQuery = useQuery({
    queryKey: ['ontology-traits'],
    queryFn: () => listOntologyTraits({ page: 1, pageSize: 20 }),
  });
  const traitMutation = useMutation({
    mutationFn: () => createOntologyTrait({
      code: traitCode,
      name: traitName,
      traitClass,
      description: traitDescription || undefined,
      ontologyRefs: traitRefs ? traitRefs.split(/[\n,]+/).map((r) => r.trim()).filter((r) => r.length > 0) : undefined,
    }),
    retry: (count, err) => isRetryableOntologyError(err) && count < 2,
    onSuccess: (res) => {
      setSavedTrait({ publicId: res.publicId, code: res.code, replayed: res.replayed });
      toast.success(res.replayed ? `Trait replayed: ${res.publicId}` : `Trait recorded: ${res.code}`);
      invalidateAll();
      setTraitCode(''); setTraitName(''); setTraitClass(''); setTraitDescription(''); setTraitRefs('');
      if (termSuggestion) {
        const next = new URLSearchParams(searchParams);
        next.delete('proposedTermId'); next.delete('proposedTermName'); next.delete('proposedRelease');
        setSearchParams(next, { replace: true });
      }
    },
    onError: (err: unknown) => toast.error(formatOntologyApiError(err)),
  });

  // ── Methods ──
  const [methodCode, setMethodCode] = useState('');
  const [methodName, setMethodName] = useState('');
  const [methodClass, setMethodClass] = useState('');
  const [methodDescription, setMethodDescription] = useState('');
  const [methodFormula, setMethodFormula] = useState('');
  const [savedMethod, setSavedMethod] = useState<SavedRecord | null>(null);
  const methodsQuery = useQuery({
    queryKey: ['ontology-methods'],
    queryFn: () => listOntologyMethods({ page: 1, pageSize: 20 }),
  });
  const methodMutation = useMutation({
    mutationFn: () => createOntologyMethod({
      code: methodCode,
      name: methodName,
      methodClass,
      description: methodDescription || undefined,
      formula: methodFormula || undefined,
    }),
    retry: (count, err) => isRetryableOntologyError(err) && count < 2,
    onSuccess: (res) => {
      setSavedMethod({ publicId: res.publicId, code: res.code, replayed: res.replayed });
      toast.success(res.replayed ? `Method replayed: ${res.publicId}` : `Method recorded: ${res.code}`);
      invalidateAll();
      setMethodCode(''); setMethodName(''); setMethodClass(''); setMethodDescription(''); setMethodFormula('');
    },
    onError: (err: unknown) => toast.error(formatOntologyApiError(err)),
  });

  // ── Scales ──
  const [scaleCode, setScaleCode] = useState('');
  const [scaleName, setScaleName] = useState('');
  const [datatype, setDatatype] = useState('');
  const [decimalPlaces, setDecimalPlaces] = useState('');
  const [validValues, setValidValues] = useState('');
  const [unit, setUnit] = useState('');
  const [savedScale, setSavedScale] = useState<SavedRecord | null>(null);
  const scalesQuery = useQuery({
    queryKey: ['ontology-scales'],
    queryFn: () => listOntologyScales({ page: 1, pageSize: 20 }),
  });
  const scaleMutation = useMutation({
    mutationFn: () => {
      const places = decimalPlaces.trim() === '' ? undefined : Number(decimalPlaces);
      if (places !== undefined && (!Number.isInteger(places) || places < 0 || places > 6)) {
        throw new OntologyApiError('invalid_input', 'Decimal places must be an integer 0..6.', 422);
      }
      return createOntologyScale({
        code: scaleCode,
        name: scaleName,
        datatype,
        decimalPlaces: places,
        validValues: validValues ? validValues.split(/[\n,]+/).map((v) => v.trim()).filter((v) => v.length > 0) : undefined,
        unit: unit || undefined,
      });
    },
    retry: (count, err) => isRetryableOntologyError(err) && count < 2,
    onSuccess: (res) => {
      setSavedScale({ publicId: res.publicId, code: res.code, replayed: res.replayed });
      toast.success(res.replayed ? `Scale replayed: ${res.publicId}` : `Scale recorded: ${res.code}`);
      invalidateAll();
      setScaleCode(''); setScaleName(''); setDatatype(''); setDecimalPlaces(''); setValidValues(''); setUnit('');
    },
    onError: (err: unknown) => toast.error(formatOntologyApiError(err)),
  });

  const registryList = (
    isLoading: boolean,
    isError: boolean,
    error: unknown,
    rows: { publicId: string; code: string; name: string; extra?: string; replayed: boolean }[],
    total: number,
    refetch: () => void,
    emptyHint: string,
  ) => (
    <div className="border-t pt-3">
      {isLoading ? (<div className="space-y-2"><Skeleton className="h-8 w-full" /><Skeleton className="h-8 w-full" /></div>)
        : isError ? (<ErrorBox error={error} onRetry={refetch} />)
        : rows.length === 0 ? (<p className="text-sm text-muted-foreground text-center py-4">{emptyHint}</p>)
        : (<div className="space-y-1 max-h-48 overflow-y-auto">{rows.map((r) => (
          <div key={r.publicId} className="flex items-center gap-3 p-2 bg-muted rounded text-sm">
            <span className="font-mono font-medium">{r.code}</span><span className="truncate">{r.name}</span>
            {r.extra && <Badge variant="outline" className="font-mono">{r.extra}</Badge>}
            {r.replayed && <Badge variant="secondary">replayed</Badge>}
            <span className="ml-auto font-mono text-xs text-muted-foreground truncate max-w-[140px]" title={r.publicId}>{r.publicId.slice(0, 8)}…</span>
          </div>))}<p className="text-xs text-muted-foreground">Showing {rows.length} of {total} — byte/codepoint order.</p></div>)}
    </div>
  );

  return (
    <div className="max-w-5xl mx-auto space-y-6 animate-fade-in">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-2xl lg:text-3xl font-bold">Variable Setup</h1>
          <p className="text-muted-foreground mt-1">Trait + method + scale registries. A variable binds one of each — record them here first.</p>
        </div>
        <Button variant="outline" asChild><Link to="/variables">Variables →</Link></Button>
      </div>

      {termSuggestion && (
        <div className="rounded-md border bg-muted/30 p-3 text-sm" role="status">
          Source suggestion: <strong>{termSuggestion.name}</strong> ({termSuggestion.id}, {termSuggestion.release}).
          This is not registered, approved, or considered scientifically equivalent. Choose your local code and class before recording.
        </div>
      )}

      {/* ── Trait ── */}
      <Card>
        <CardHeader>
          <CardTitle>1. Trait</CardTitle>
          <CardDescription>What is measured. Class is free text — no vocabulary to pick from.</CardDescription>
        </CardHeader>
        <CardContent className="space-y-4">
          <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
            <div className="space-y-2"><Label htmlFor="trait-code">Code *</Label><Input id="trait-code" value={traitCode} onChange={(e) => setTraitCode(e.target.value)} placeholder="HT" className="font-mono" /></div>
            <div className="space-y-2"><Label htmlFor="trait-name">Name *</Label><Input id="trait-name" value={traitName} onChange={(e) => setTraitName(e.target.value)} placeholder="Plant height" /></div>
            <div className="space-y-2"><Label htmlFor="trait-class">Class *</Label><Input id="trait-class" value={traitClass} onChange={(e) => setTraitClass(e.target.value)} placeholder="Morphological" /></div>
          </div>
          <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
            <div className="space-y-2"><Label htmlFor="trait-description">Description</Label><Input id="trait-description" value={traitDescription} onChange={(e) => setTraitDescription(e.target.value)} placeholder="Optional (≤1000)" /></div>
            <div className="space-y-2"><Label htmlFor="trait-refs">Ontology refs (CO terms, comma/newline separated)</Label><Input id="trait-refs" value={traitRefs} onChange={(e) => setTraitRefs(e.target.value)} placeholder="CO_334:0000012" className="font-mono text-xs" /></div>
          </div>
          <p className="text-xs text-muted-foreground">Refs are opaque plain strings (≤16, ≤128 chars), never resolved.</p>
          <Button onClick={() => traitMutation.mutate()} disabled={!traitCode.trim() || !traitName.trim() || !traitClass.trim() || traitMutation.isPending}>
            {traitMutation.isPending ? 'Recording...' : 'Record Trait'}
          </Button>
          {traitMutation.isPending && <p className="text-sm text-muted-foreground animate-pulse" aria-live="polite">Loading — registering trait...</p>}
          {traitMutation.isError && <ErrorBox error={traitMutation.error} onRetry={() => traitsQuery.refetch()} />}
          {savedTrait && !traitMutation.isPending && !traitMutation.isError && <SavedBanner saved={savedTrait} kind="trait" />}
          {registryList(traitsQuery.isLoading, traitsQuery.isError, traitsQuery.error,
            (traitsQuery.data?.data ?? []).map((t) => ({ publicId: t.publicId, code: t.code, name: t.name, extra: t.traitClass, replayed: t.replayed })),
            traitsQuery.data?.pagination.total ?? 0, () => traitsQuery.refetch(), 'Empty — no traits in this tenant yet.')}
        </CardContent>
      </Card>

      {/* ── Method ── */}
      <Card>
        <CardHeader>
          <CardTitle>2. Method</CardTitle>
          <CardDescription>How it is measured. Class is free text.</CardDescription>
        </CardHeader>
        <CardContent className="space-y-4">
          <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
            <div className="space-y-2"><Label htmlFor="method-code">Code *</Label><Input id="method-code" value={methodCode} onChange={(e) => setMethodCode(e.target.value)} placeholder="RULER" className="font-mono" /></div>
            <div className="space-y-2"><Label htmlFor="method-name">Name *</Label><Input id="method-name" value={methodName} onChange={(e) => setMethodName(e.target.value)} placeholder="Ruler measurement" /></div>
            <div className="space-y-2"><Label htmlFor="method-class">Class *</Label><Input id="method-class" value={methodClass} onChange={(e) => setMethodClass(e.target.value)} placeholder="Measurement" /></div>
          </div>
          <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
            <div className="space-y-2"><Label htmlFor="method-description">Description</Label><Input id="method-description" value={methodDescription} onChange={(e) => setMethodDescription(e.target.value)} placeholder="Optional (≤1000)" /></div>
            <div className="space-y-2"><Label htmlFor="method-formula">Formula</Label><Input id="method-formula" value={methodFormula} onChange={(e) => setMethodFormula(e.target.value)} placeholder="Optional (≤1000)" className="font-mono text-xs" /></div>
          </div>
          <Button onClick={() => methodMutation.mutate()} disabled={!methodCode.trim() || !methodName.trim() || !methodClass.trim() || methodMutation.isPending}>
            {methodMutation.isPending ? 'Recording...' : 'Record Method'}
          </Button>
          {methodMutation.isPending && <p className="text-sm text-muted-foreground animate-pulse" aria-live="polite">Loading — registering method...</p>}
          {methodMutation.isError && <ErrorBox error={methodMutation.error} onRetry={() => methodsQuery.refetch()} />}
          {savedMethod && !methodMutation.isPending && !methodMutation.isError && <SavedBanner saved={savedMethod} kind="method" />}
          {registryList(methodsQuery.isLoading, methodsQuery.isError, methodsQuery.error,
            (methodsQuery.data?.data ?? []).map((m) => ({ publicId: m.publicId, code: m.code, name: m.name, extra: m.methodClass, replayed: m.replayed })),
            methodsQuery.data?.pagination.total ?? 0, () => methodsQuery.refetch(), 'Empty — no methods in this tenant yet.')}
        </CardContent>
      </Card>

      {/* ── Scale ── */}
      <Card>
        <CardHeader>
          <CardTitle>3. Scale</CardTitle>
          <CardDescription>Units and value domain. Datatype is the one restricted vocabulary here.</CardDescription>
        </CardHeader>
        <CardContent className="space-y-4">
          <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
            <div className="space-y-2"><Label htmlFor="scale-code">Code *</Label><Input id="scale-code" value={scaleCode} onChange={(e) => setScaleCode(e.target.value)} placeholder="CM" className="font-mono" /></div>
            <div className="space-y-2"><Label htmlFor="scale-name">Name *</Label><Input id="scale-name" value={scaleName} onChange={(e) => setScaleName(e.target.value)} placeholder="Centimeters" /></div>
            <div className="space-y-2">
              <Label>Datatype *</Label>
              <Select value={datatype} onValueChange={setDatatype}>
                <SelectTrigger><SelectValue placeholder="Select datatype..." /></SelectTrigger>
                <SelectContent>
                  {SCALE_DATATYPES.map((d) => (
                    <SelectItem key={d.code} value={d.code}>{d.code} — {d.label}</SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>
          </div>
          <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
            <div className="space-y-2"><Label htmlFor="decimal-places">Decimal places</Label><Input id="decimal-places" value={decimalPlaces} onChange={(e) => setDecimalPlaces(e.target.value)} placeholder="0..6" inputMode="numeric" /></div>
            <div className="space-y-2"><Label htmlFor="scale-unit">Unit</Label><Input id="scale-unit" value={unit} onChange={(e) => setUnit(e.target.value)} placeholder="cm (≤32)" /></div>
            <div className="space-y-2"><Label htmlFor="valid-values">Valid values (comma/newline separated)</Label><Input id="valid-values" value={validValues} onChange={(e) => setValidValues(e.target.value)} placeholder="≤64 values, ≤64 chars each" className="font-mono text-xs" /></div>
          </div>
          <Button onClick={() => scaleMutation.mutate()} disabled={!scaleCode.trim() || !scaleName.trim() || !datatype || scaleMutation.isPending}>
            {scaleMutation.isPending ? 'Recording...' : 'Record Scale'}
          </Button>
          {scaleMutation.isPending && <p className="text-sm text-muted-foreground animate-pulse" aria-live="polite">Loading — registering scale...</p>}
          {scaleMutation.isError && <ErrorBox error={scaleMutation.error} onRetry={() => scalesQuery.refetch()} />}
          {savedScale && !scaleMutation.isPending && !scaleMutation.isError && <SavedBanner saved={savedScale} kind="scale" />}
          {registryList(scalesQuery.isLoading, scalesQuery.isError, scalesQuery.error,
            (scalesQuery.data?.data ?? []).map((s) => ({ publicId: s.publicId, code: s.code, name: s.name, extra: s.datatype, replayed: s.replayed })),
            scalesQuery.data?.pagination.total ?? 0, () => scalesQuery.refetch(), 'Empty — no scales in this tenant yet.')}
        </CardContent>
      </Card>

      <Card><CardContent className="p-4 text-xs text-muted-foreground">States per section: loading (button disabled + pulse + skeleton list), empty (first-record note), error with explicit 409/422/401/403/429 codes + denial echo + retry, success with replayed badge. Contract: POST /api/v2/ontology/&#123;traits,methods,scales&#125; (code+name+class-or-datatype, idempotencyKey, publicId UUIDv7). GET order byte/codepoint; search literal prefix on code OR name. Off-vocabulary datatype, decimal places outside 0..6, or value bounds are denied 422.</CardContent></Card>
    </div>
  );
}
