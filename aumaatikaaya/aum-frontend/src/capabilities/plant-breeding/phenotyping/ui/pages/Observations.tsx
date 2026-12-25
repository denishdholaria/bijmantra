/**
 * Observations — cell-owned values.
 * Frozen contract: `cell-shard-backend/boundary-phenotype/openapi/phenotype-v1.json`.
 * Value is opaque (never parsed), observedAt preserved byte-identical, unitRef
 * existence-gated in-tenant, variableRef opaque UUID never resolved.
 */
import { useState } from 'react';
import { readNavParam } from '@/shared/lib/nav-params';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Link, useSearchParams } from 'react-router-dom';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Badge } from '@/components/ui/badge';
import { Skeleton } from '@/components/ui/skeleton';
import { RefreshCw } from 'lucide-react';
import {
  listPhenotypeObservations,
  PhenotypeApiError,
  formatPhenotypeApiError,
} from '@/capabilities/plant-breeding/phenotyping/data/phenotypeObservations';

export function Observations() {
  // Navigation context (e.g. observation links carrying search/unitCode) seeds
  // applied filters AND inputs ONCE at mount. User edits win afterwards.
  const [searchParams] = useSearchParams();
  const [navParams] = useState(() => new URLSearchParams(searchParams.toString()));
  const [page, setPage] = useState(1);
  const [search, setSearch] = useState(() => readNavParam(navParams, 'search'));
  const [unitCode, setUnitCode] = useState(() => readNavParam(navParams, 'unitCode'));
  const [variableRef, setVariableRef] = useState('');
  const [searchInput, setSearchInput] = useState(() => readNavParam(navParams, 'search'));
  const [unitCodeInput, setUnitCodeInput] = useState(() => readNavParam(navParams, 'unitCode'));
  const [variableRefInput, setVariableRefInput] = useState('');
  const queryClient = useQueryClient();
  const pageSize = 50;

  const { data, isLoading, error, isFetching } = useQuery({
    queryKey: ['phenotype-observations', search, unitCode, variableRef, page],
    queryFn: () =>
      listPhenotypeObservations({
        search: search || undefined,
        unitCode: unitCode || undefined,
        variableRef: variableRef || undefined,
        page,
        pageSize,
      }),
  });

  const observations = data?.data ?? [];
  const total = data?.pagination.total ?? 0;
  const totalPages = Math.max(1, Math.ceil(total / pageSize));
  const apiError = error instanceof PhenotypeApiError ? error : null;

  const onSearch = (e: React.FormEvent) => {
    e.preventDefault();
    setSearch(searchInput.trim());
    setUnitCode(unitCodeInput.trim());
    setVariableRef(variableRefInput.trim());
    setPage(1);
  };

  return (
    <div className="space-y-4 lg:space-y-6 animate-fade-in">
      <div className="flex flex-col sm:flex-row items-start sm:items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl lg:text-3xl font-bold">Observations</h1>
          <p className="text-muted-foreground mt-1">Opaque values — never parsed by the cell; timestamps byte-identical RFC3339</p>
        </div>
        <Button asChild><Link to="/observations/collect">Collect Data</Link></Button>
      </div>

      <Card>
        <CardContent className="p-4">
          <form className="flex flex-col lg:flex-row gap-4" onSubmit={onSearch}>
            <Input placeholder="Search code prefix (literal)..." value={searchInput} onChange={(e) => setSearchInput(e.target.value)} className="flex-1" aria-label="Search observations" />
            <Input placeholder="Filter by unit code (exact)..." value={unitCodeInput} onChange={(e) => setUnitCodeInput(e.target.value)} className="flex-1" aria-label="Filter by unit code" />
            <Input placeholder="Filter by variableRef UUID..." value={variableRefInput} onChange={(e) => setVariableRefInput(e.target.value)} className="flex-1 font-mono text-xs" aria-label="Filter by variableRef" />
            <Button type="submit" variant="outline">Apply</Button>
            {(search || unitCode || variableRef) && (
              <Button
                type="button"
                variant="ghost"
                onClick={() => {
                  setSearch(''); setUnitCode(''); setVariableRef('');
                  setSearchInput(''); setUnitCodeInput(''); setVariableRefInput('');
                  setPage(1);
                }}
              >
                Clear
              </Button>
            )}
          </form>
        </CardContent>
      </Card>

      <div className="grid grid-cols-2 lg:grid-cols-4 gap-4">
        <Card><CardContent className="p-4 text-center"><div className="text-3xl font-bold text-primary">{total}</div><div className="text-sm text-muted-foreground">Total Observations {isFetching && <span className="animate-pulse">·</span>}</div></CardContent></Card>
        <Card><CardContent className="p-4 text-center"><div className="text-3xl font-bold">byte</div><div className="text-sm text-muted-foreground">Value identical</div></CardContent></Card>
        <Card><CardContent className="p-4 text-center"><div className="text-3xl font-bold">RFC3339</div><div className="text-sm text-muted-foreground">Timestamp identical</div></CardContent></Card>
        <Card><CardContent className="p-4 text-center"><div className="text-3xl font-bold">unitRef</div><div className="text-sm text-muted-foreground">Existence-gated</div></CardContent></Card>
      </div>

      <Card>
        <CardHeader><CardTitle>Recent Observations — page {page} of {totalPages}</CardTitle></CardHeader>
        <CardContent className="p-0">
          {isLoading ? (
            <div className="p-6 space-y-4"><Skeleton className="h-12 w-full" /><Skeleton className="h-12 w-full" /><Skeleton className="h-12 w-full" /></div>
          ) : error ? (
            <div className="p-12 text-center space-y-3">
              <div className="text-6xl">⚠️</div>
              <h3 className="text-lg font-semibold text-red-600">Error Loading Observations</h3>
              <p className="text-sm text-muted-foreground">{formatPhenotypeApiError(error)}</p>
              {apiError && (
                <div className="flex flex-wrap gap-2 justify-center">
                  <Badge variant="outline">code: {apiError.code}</Badge><Badge variant="outline">status: {apiError.status}</Badge>
                  {apiError.code === 'invalid_input' && <Badge variant="secondary">422 — missing unitRef or bad UUID/value</Badge>}
                  {apiError.code === 'rate_limited' && <Badge variant="secondary">429 — identity budget</Badge>}
                </div>
              )}
              <Button variant="outline" onClick={() => queryClient.invalidateQueries({ queryKey: ['phenotype-observations'] })}><RefreshCw className="h-4 w-4 mr-2" /> Retry</Button>
            </div>
          ) : observations.length === 0 ? (
            <div className="p-12 text-center space-y-3">
              <div className="text-6xl">📊</div>
              <h3 className="text-xl font-bold">No Observations Yet</h3>
              <p className="text-muted-foreground">Create a unit first, then collect. Missing <code>unitRef</code> is denied 422; variableRef stays opaque.</p>
              {(search || unitCode || variableRef) && <p className="text-sm text-muted-foreground">Filters matched 0 rows. UnitCode is exact in-tenant; variableRef is exact UUID string match.</p>}
              <div className="flex gap-4 justify-center">
                <Button asChild><Link to="/observations/collect">Collect Data</Link></Button>
                <Button variant="outline" asChild><Link to="/observationunits/new">Create Unit</Link></Button>
              </div>
            </div>
          ) : (
            <>
              <div className="overflow-x-auto">
                <table className="w-full" style={{ minWidth: '1000px' }}>
                  <thead className="bg-muted/50 border-b">
                    <tr>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Code</th>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Value</th>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Observed At</th>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Unit Ref</th>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Variable Ref</th>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Public ID</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y">
                    {observations.map((obs) => (
                      <tr key={obs.publicId} className="hover:bg-muted/30">
                        <td className="px-4 py-3 font-mono font-medium">{obs.code} {obs.replayed && <Badge variant="secondary" className="ml-2">replayed</Badge>}</td>
                        <td className="px-4 py-3"><Badge variant="secondary" className="font-mono">{obs.value}</Badge></td>
                        <td className="px-4 py-3 text-xs font-mono">{obs.observedAt ?? '-'}</td>
                        <td className="px-4 py-3 text-xs font-mono truncate max-w-[160px]" title={obs.unitRef}>{obs.unitRef}</td>
                        <td className="px-4 py-3 text-xs font-mono truncate max-w-[160px]" title={obs.variableRef}>
                          <Link to={`/variables/${encodeURIComponent(obs.variableRef)}`} className="text-primary hover:underline">
                            {obs.variableRef.slice(0, 8)}…
                          </Link>
                        </td>
                        <td className="px-4 py-3 text-xs font-mono truncate max-w-[140px]" title={obs.publicId}>{obs.publicId.slice(0, 8)}…</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
              <div className="px-6 py-4 border-t flex items-center justify-between">
                <div className="text-sm text-muted-foreground">Page {page} of {totalPages} ({total} total) — query is `code LIKE %` escaped literal; unitCode exact in-tenant</div>
                <div className="flex gap-2">
                  <Button variant="outline" size="sm" onClick={() => setPage((p) => Math.max(1, p - 1))} disabled={page === 1}>Previous</Button>
                  <Button variant="outline" size="sm" onClick={() => setPage((p) => p + 1)} disabled={page >= totalPages}>Next</Button>
                </div>
              </div>
            </>
          )}
        </CardContent>
      </Card>

      <Card><CardContent className="p-4 text-xs text-muted-foreground">Contract: POST /api/v2/phenotype/observations (code, variableRef UUID, unitRef UUID existence-gated, value 1..1000, observedAt RFC3339 optional, idempotencyKey, publicId UUIDv7). GET filters: search literal prefix, unitCode exact, variableRef exact. Errors: 409 idempotency_conflict, 422 invalid_input (missing unit, bad UUIDs, empty value, bad timestamp, reused code), 401/403/429 as above.</CardContent></Card>
    </div>
  );
}
