/**
 * Observation Units — cell-owned registry.
 * Frozen contract: `cell-shard-backend/boundary-phenotype/openapi/phenotype-v1.json`.
 * This page speaks only the phenotype boundary (no BrAPI, no apiClient).
 * Opaque refs (germplasmRef/studyRef) are stored verbatim, never resolved.
 */
import { useState } from 'react';
import { readNavParam } from '@/shared/lib/nav-params';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Link, useSearchParams } from 'react-router-dom';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Badge } from '@/components/ui/badge';
import { CopyButton } from '@/components/ui/copy-button';
import { Skeleton } from '@/components/ui/skeleton';
import { RefreshCw } from 'lucide-react';
import {
  listPhenotypeUnits,
  PhenotypeApiError,
  formatPhenotypeApiError,
} from '@/capabilities/plant-breeding/phenotyping/data/phenotypeObservations';

export function ObservationUnits() {
  // Navigation context (e.g. /observationunits?studyRef=<uuid> from a study
  // row) seeds applied filters AND inputs ONCE at mount. User edits win.
  const [searchParams] = useSearchParams();
  const [navParams] = useState(() => new URLSearchParams(searchParams.toString()));
  const [page, setPage] = useState(1);
  const [search, setSearch] = useState(() => readNavParam(navParams, 'search'));
  const [studyRef, setStudyRef] = useState(() => readNavParam(navParams, 'studyRef'));
  const [searchInput, setSearchInput] = useState(() => readNavParam(navParams, 'search'));
  const [studyRefInput, setStudyRefInput] = useState(() => readNavParam(navParams, 'studyRef'));
  const queryClient = useQueryClient();
  const pageSize = 50;

  const { data, isLoading, error, isFetching } = useQuery({
    queryKey: ['phenotype-units', search, studyRef, page],
    queryFn: () => listPhenotypeUnits({
      search: search || undefined,
      studyRef: studyRef || undefined,
      page,
      pageSize,
    }),
  });

  const units = data?.data ?? [];
  const total = data?.pagination.total ?? 0;
  const totalPages = Math.max(1, Math.ceil(total / pageSize));
  const apiError = error instanceof PhenotypeApiError ? error : null;

  return (
    <div className="space-y-4 lg:space-y-6 animate-fade-in">
      <div className="flex flex-col sm:flex-row items-start sm:items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl lg:text-3xl font-bold">Observation Units</h1>
          <p className="text-muted-foreground mt-1">Cell-owned units — code unique per tenant, append-only, opaque refs never resolved</p>
        </div>
        <Button asChild>
          <Link to="/observationunits/new">New Unit</Link>
        </Button>
      </div>

      <Card>
        <CardContent className="p-4">
          <form
            className="flex flex-col sm:flex-row gap-4"
            onSubmit={(e) => {
              e.preventDefault();
              setSearch(searchInput.trim());
              setStudyRef(studyRefInput.trim());
              setPage(1);
            }}
          >
            <Input
              placeholder="Filter by code or name prefix..."
              value={searchInput}
              onChange={(e) => setSearchInput(e.target.value)}
              className="flex-1"
              aria-label="Filter units"
            />
            <Input
              placeholder="Filter by studyRef UUID (exact)..."
              value={studyRefInput}
              onChange={(e) => setStudyRefInput(e.target.value)}
              className="flex-1 font-mono text-xs"
              aria-label="Filter by study ref"
            />
            <Button type="submit" variant="outline">Search</Button>
            {(search || studyRef) && (
              <Button
                type="button"
                variant="ghost"
                onClick={() => {
                  setSearch('');
                  setStudyRef('');
                  setSearchInput('');
                  setStudyRefInput('');
                  setPage(1);
                }}
              >
                Clear
              </Button>
            )}
          </form>
          {studyRef && (
            <p className="mt-2 text-xs text-muted-foreground">Showing units of study <span className="font-mono">{studyRef.slice(0, 8)}…</span> (exact opaque match; units without a study ref never match).</p>
          )}
        </CardContent>
      </Card>

      <div className="grid grid-cols-2 lg:grid-cols-4 gap-4">
        <Card><CardContent className="p-4 text-center"><div className="text-3xl font-bold text-primary">{total}</div><div className="text-sm text-muted-foreground">Total Units {isFetching && <span className="animate-pulse">·</span>}</div></CardContent></Card>
        <Card><CardContent className="p-4 text-center"><div className="text-3xl font-bold">code</div><div className="text-sm text-muted-foreground">Curator-assigned identity</div></CardContent></Card>
        <Card><CardContent className="p-4 text-center"><div className="text-3xl font-bold">opaque</div><div className="text-sm text-muted-foreground">Refs never resolved</div></CardContent></Card>
        <Card><CardContent className="p-4 text-center"><div className="text-3xl font-bold">RLS</div><div className="text-sm text-muted-foreground">Tenant-isolated</div></CardContent></Card>
      </div>

      <Card>
        <CardHeader><CardTitle>Units — byte/codepoint order, page {page} of {totalPages}</CardTitle></CardHeader>
        <CardContent className="p-0">
          {isLoading ? (
            <div className="p-6 space-y-4"><Skeleton className="h-12 w-full" /><Skeleton className="h-12 w-full" /><Skeleton className="h-12 w-full" /></div>
          ) : error ? (
            <div className="p-12 text-center space-y-3">
              <div className="text-6xl">⚠️</div>
              <h3 className="text-lg font-semibold text-red-600">Error Loading Units</h3>
              <p className="text-sm text-muted-foreground">{formatPhenotypeApiError(error)}</p>
              {apiError && (
                <div className="flex flex-wrap gap-2 justify-center">
                  <Badge variant="outline">code: {apiError.code}</Badge>
                  <Badge variant="outline">status: {apiError.status}</Badge>
                  {apiError.code === 'unauthorized' && <Badge variant="secondary">401 — check OIDC or VITE_DEV_TENANT_ID</Badge>}
                  {apiError.code === 'tenant_scope' && <Badge variant="secondary">403 tenant_scope — wrong tenant</Badge>}
                  {apiError.code === 'rate_limited' && <Badge variant="secondary">429 — retry next window</Badge>}
                </div>
              )}
              <Button variant="outline" onClick={() => queryClient.invalidateQueries({ queryKey: ['phenotype-units'] })}>
                <RefreshCw className="h-4 w-4 mr-2" /> Retry
              </Button>
            </div>
          ) : units.length === 0 ? (
            <div className="p-12 text-center space-y-3">
              <div className="text-6xl">🌿</div>
              <h3 className="text-xl font-bold">No Observation Units Yet</h3>
              <p className="text-muted-foreground">Create the first unit — code is unique per tenant and never overwritten. The next observation will existence-check this unit.</p>
              {search && <p className="text-sm text-muted-foreground">Search prefix “{search}” matched 0 rows (LIKE-escaped literal).</p>}
              <Button asChild><Link to="/observationunits/new">Create First Unit</Link></Button>
            </div>
          ) : (
            <>
              <div className="overflow-x-auto">
                <table className="w-full" style={{ minWidth: '900px' }}>
                  <thead className="bg-muted/50 border-b">
                    <tr>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Code</th>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Name</th>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Level</th>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Public ID</th>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Germplasm Ref</th>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Study Ref</th>
                      <th className="px-4 py-3 text-right text-xs font-medium text-muted-foreground uppercase">Observe</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y">
                    {units.map((u) => (
                      <tr key={u.publicId} className="hover:bg-muted/30">
                        <td className="px-4 py-3 font-medium font-mono">{u.code} {u.replayed && <Badge variant="secondary" className="ml-2">replayed</Badge>}</td>
                        <td className="px-4 py-3 text-sm">{u.name}</td>
                        <td className="px-4 py-3"><Badge variant="outline">{u.level ?? '-'}</Badge></td>
                        <td className="px-4 py-3 text-xs font-mono truncate max-w-[180px]" title={u.publicId}>{u.publicId}</td>
                        <td className="px-4 py-3 text-xs font-mono truncate max-w-[140px]" title={u.germplasmRef ?? ''}>{u.germplasmRef ?? '-'}</td>
                        <td className="px-4 py-3 text-xs font-mono truncate max-w-[140px]" title={u.studyRef ?? ''}>{u.studyRef ?? '-'}</td>
                        <td className="px-4 py-3 text-right whitespace-nowrap">
                          <CopyButton value={u.publicId} label={`public ID of ${u.code}`} />
                          <Button variant="link" size="sm" asChild>
                            <Link to={`/observations?unitCode=${encodeURIComponent(u.code)}`}>View Observations</Link>
                          </Button>
                          <Button variant="link" size="sm" asChild>
                            <Link to={`/observations/collect?unit=${encodeURIComponent(u.publicId)}`}>Collect</Link>
                          </Button>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
              <div className="px-6 py-4 border-t flex items-center justify-between">
                <div className="text-sm text-muted-foreground">Page {page} of {totalPages} ({total} total) — ordered by code, literal prefix search</div>
                <div className="flex gap-2">
                  <Button variant="outline" size="sm" onClick={() => setPage((p) => Math.max(1, p - 1))} disabled={page === 1}>Previous</Button>
                  <Button variant="outline" size="sm" onClick={() => setPage((p) => p + 1)} disabled={page >= totalPages}>Next</Button>
                </div>
              </div>
            </>
          )}
        </CardContent>
      </Card>

      <Card><CardContent className="p-4 text-xs text-muted-foreground">Contract: POST /api/v2/phenotype/units (code+name, optional level/germplasmRef/studyRef UUIDs, idempotencyKey, publicId UUIDv7). GET order is byte/codepoint; search is LIKE-escaped literal prefix on code OR name. Errors: 401 unauthorized, 403 tenant_scope/not_writer, 409 idempotency_conflict, 422 invalid_input (bad code/reused code), 429 rate_limited, 413 body limit 16 KiB, 503 not_ready.</CardContent></Card>
    </div>
  );
}
