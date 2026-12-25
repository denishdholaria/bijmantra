/**
 * Crosses — cell-owned cross registry.
 * Frozen contract: `cell-shard-backend/boundary-breeding/openapi/breeding-v1.json`.
 * This page speaks only the breeding boundary (no BrAPI, no apiClient).
 * The registry is append-only: no update or delete exists, so none is
 * offered. Parents are opaque UUIDs stored verbatim, never resolved.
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
  BreedingApiError,
  formatBreedingApiError,
  listBreedingCrosses,
} from '@/capabilities/plant-breeding/breeding-workflows/data/breedingCrosses';

export function Crosses() {
  const [searchParams] = useSearchParams();
  const [navParams] = useState(() => new URLSearchParams(searchParams.toString()));
  const [page, setPage] = useState(1);
  const [search, setSearch] = useState(() => readNavParam(navParams, 'search'));
  const [projectCode, setProjectCode] = useState(() => readNavParam(navParams, 'projectCode'));
  const [searchInput, setSearchInput] = useState(() => readNavParam(navParams, 'search'));
  const [projectCodeInput, setProjectCodeInput] = useState(() => readNavParam(navParams, 'projectCode'));
  const queryClient = useQueryClient();
  const pageSize = 20;

  const { data, isLoading, error, isFetching } = useQuery({
    queryKey: ['breeding-crosses', search, projectCode, page],
    queryFn: () =>
      listBreedingCrosses({
        search: search || undefined,
        projectCode: projectCode || undefined,
        page,
        pageSize,
      }),
  });

  const crosses = data?.data ?? [];
  const total = data?.pagination.total ?? 0;
  const totalPages = Math.max(1, Math.ceil(total / pageSize));
  const apiError = error instanceof BreedingApiError ? error : null;

  const onSearch = (e: React.FormEvent) => {
    e.preventDefault();
    setSearch(searchInput.trim());
    setProjectCode(projectCodeInput.trim());
    setPage(1);
  };

  return (
    <div className="space-y-4 lg:space-y-6 animate-fade-in">
      <div className="flex flex-col sm:flex-row items-start sm:items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl lg:text-3xl font-bold">Crosses</h1>
          <p className="text-muted-foreground mt-1">Project-gated crosses — opaque parents, append-only, tenant-isolated</p>
        </div>
        <div className="flex gap-2">
          <Button variant="outline" asChild><Link to="/crosses/lineage">Cross Plans and Pedigree</Link></Button>
          <Button variant="outline" asChild><Link to="/crossingprojects">Projects</Link></Button>
          <Button asChild><Link to="/crosses/new">New Cross</Link></Button>
        </div>
      </div>

      <Card>
        <CardContent className="p-4">
          <form className="flex flex-col sm:flex-row gap-3" onSubmit={onSearch}>
            <Input
              placeholder="Filter by code or name prefix (literal)..."
              value={searchInput}
              onChange={(e) => setSearchInput(e.target.value)}
              className="flex-1"
              aria-label="Filter crosses"
            />
            <Input
              placeholder="Filter by project code (exact)..."
              value={projectCodeInput}
              onChange={(e) => setProjectCodeInput(e.target.value)}
              className="sm:max-w-[240px] font-mono text-xs"
              aria-label="Filter by project code"
            />
            <Button type="submit" variant="outline">Search</Button>
            {(search || projectCode) && (
              <Button
                type="button"
                variant="ghost"
                onClick={() => {
                  setSearch(''); setProjectCode('');
                  setSearchInput(''); setProjectCodeInput('');
                  setPage(1);
                }}
              >
                Clear
              </Button>
            )}
          </form>
        </CardContent>
      </Card>

      <Card>
        <CardHeader><CardTitle>Crosses — byte/codepoint order, page {page} of {totalPages} ({total} total){isFetching && <span className="animate-pulse"> ·</span>}</CardTitle></CardHeader>
        <CardContent className="p-0">
          {isLoading ? (
            <div className="p-6 space-y-4"><Skeleton className="h-16 w-full" /><Skeleton className="h-16 w-full" /><Skeleton className="h-16 w-full" /></div>
          ) : error ? (
            <div className="p-12 text-center space-y-3">
              <div className="text-6xl">⚠️</div>
              <h3 className="text-lg font-semibold text-red-600">Error Loading Crosses</h3>
              <p className="text-sm text-muted-foreground">{formatBreedingApiError(error)}</p>
              {apiError && (
                <div className="flex flex-wrap gap-2 justify-center">
                  <Badge variant="outline">code: {apiError.code}</Badge>
                  <Badge variant="outline">status: {apiError.status}</Badge>
                  {apiError.code === 'unauthorized' && <Badge variant="secondary">401 — check OIDC or VITE_DEV_TENANT_ID</Badge>}
                  {apiError.code === 'tenant_scope' && <Badge variant="secondary">403 tenant_scope — wrong tenant</Badge>}
                  {apiError.code === 'rate_limited' && <Badge variant="secondary">429 — retry next window</Badge>}
                </div>
              )}
              <Button variant="outline" onClick={() => queryClient.invalidateQueries({ queryKey: ['breeding-crosses'] })}>
                <RefreshCw className="h-4 w-4 mr-2" /> Retry
              </Button>
            </div>
          ) : crosses.length === 0 ? (
            <div className="p-12 text-center space-y-3">
              <div className="text-6xl">🧬</div>
              <h3 className="text-xl font-bold">{search || projectCode ? 'No Results Found' : 'No Crosses Yet'}</h3>
              <p className="text-muted-foreground">
                {search || projectCode
                  ? 'Search is a literal prefix; projectCode is exact in-tenant. Try a different filter.'
                  : 'Create a project first, then record the first cross with two parent references.'}
              </p>
              {!search && !projectCode && (
                <div className="flex gap-3 justify-center">
                  <Button asChild><Link to="/crosses/new">New Cross</Link></Button>
                  <Button variant="outline" asChild><Link to="/crossingprojects">Projects</Link></Button>
                </div>
              )}
            </div>
          ) : (
            <>
              <div className="overflow-x-auto">
                <table className="w-full" style={{ minWidth: '900px' }}>
                  <thead className="bg-muted/50 border-b">
                    <tr>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Code</th>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Name</th>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Female Parent</th>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Male Parent</th>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Type</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y">
                    {crosses.map((c) => (
                      <tr key={c.publicId} className="hover:bg-muted/30">
                        <td className="px-4 py-3">
                          <Link to={`/crosses/${c.publicId}`} className="font-mono font-medium text-primary hover:underline">
                            {c.code}
                          </Link>
                          {c.replayed && <Badge variant="secondary" className="ml-2">replayed</Badge>}
                        </td>
                        <td className="px-4 py-3 text-sm">{c.name}</td>
                        <td className="px-4 py-3 text-xs font-mono truncate max-w-[160px]" title={c.femaleParent}>{c.femaleParent.slice(0, 8)}…</td>
                        <td className="px-4 py-3 text-xs font-mono truncate max-w-[160px]" title={c.maleParent}>{c.maleParent.slice(0, 8)}…</td>
                        <td className="px-4 py-3">{c.crossType ? <Badge variant="outline">{c.crossType}</Badge> : '-'}</td>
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

      <Card><CardContent className="p-4 text-xs text-muted-foreground">Contract: POST /api/v2/breeding/crosses (code+name+projectRef+femaleParent+maleParent, idempotencyKey, publicId UUIDv7). GET order is byte/codepoint; search is LIKE-escaped literal prefix; projectCode is exact in-tenant. Parent UUIDs are opaque — a well-formed but nonexistent parent is accepted and stored by design. No update or delete exists. Detail links carry the UUIDv7 publicId. Errors: 401 unauthorized, 403 tenant_scope/not_writer, 409 idempotency_conflict, 422 invalid_input, 429 rate_limited, 413 body limit 16 KiB, 503 not_ready.</CardContent></Card>
    </div>
  );
}
