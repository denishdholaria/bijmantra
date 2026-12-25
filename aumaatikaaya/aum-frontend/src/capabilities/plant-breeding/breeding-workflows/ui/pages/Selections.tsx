/**
 * Selection Verdicts — breeder-entered decision registry.
 * Frozen contract: `cell-shard-backend/boundary-breeding/openapi/breeding-v1.json`
 * (`/api/v2/breeding/selections`). This page speaks only the breeding
 * boundary (no BrAPI, no apiClient). A verdict records a human decision
 * (advance | reject | hold | release) about an opaque subject — it is not a
 * recommendation, score, or analysis. The registry is append-only.
 */
import { useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Link, useSearchParams } from 'react-router-dom';
import { Button } from '@/components/ui/button';
import { readNavParam } from '@/shared/lib/nav-params';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Badge } from '@/components/ui/badge';
import { Skeleton } from '@/components/ui/skeleton';
import { RefreshCw } from 'lucide-react';
import {
  SelectionApiError,
  formatSelectionApiError,
  listSelectionVerdicts,
} from '@/capabilities/plant-breeding/breeding-workflows/data/selectionVerdicts';

const DECISION_STYLES: Record<string, string> = {
  advance: 'bg-emerald-600 text-white',
  reject: 'bg-red-600 text-white',
  hold: 'bg-amber-500 text-white',
  release: 'bg-blue-600 text-white',
};

export function Selections() {
  // Navigation context (e.g. /selections?subjectRef=<uuid> from a cross or
  // accession row) seeds applied filters AND inputs ONCE at mount. User edits win.
  const [searchParams] = useSearchParams();
  const [navParams] = useState(() => new URLSearchParams(searchParams.toString()));
  const [page, setPage] = useState(1);
  const [search, setSearch] = useState(() => readNavParam(navParams, 'search'));
  const [subjectRef, setSubjectRef] = useState(() => readNavParam(navParams, 'subjectRef'));
  const [searchInput, setSearchInput] = useState(() => readNavParam(navParams, 'search'));
  const [subjectRefInput, setSubjectRefInput] = useState(() => readNavParam(navParams, 'subjectRef'));
  const queryClient = useQueryClient();
  const pageSize = 20;

  const { data, isLoading, error, isFetching } = useQuery({
    queryKey: ['selection-verdicts', search, subjectRef, page],
    queryFn: () => listSelectionVerdicts({
      search: search || undefined,
      subjectRef: subjectRef || undefined,
      page,
      pageSize,
    }),
  });

  const verdicts = data?.data ?? [];
  const total = data?.pagination.total ?? 0;
  const totalPages = Math.max(1, Math.ceil(total / pageSize));
  const apiError = error instanceof SelectionApiError ? error : null;

  return (
    <div className="space-y-4 lg:space-y-6 animate-fade-in">
      <div className="flex flex-col sm:flex-row items-start sm:items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl lg:text-3xl font-bold">Selection Verdicts</h1>
          <p className="text-muted-foreground mt-1">Breeder decisions — verdicts, not recommendations{isFetching && <span className="animate-pulse"> ·</span>}</p>
        </div>
        <Button asChild><Link to="/selections/new">New Verdict</Link></Button>
      </div>

      <Card>
        <CardContent className="p-4">
          <form
            className="flex flex-col sm:flex-row gap-3"
            onSubmit={(e) => { e.preventDefault(); setSearch(searchInput.trim()); setSubjectRef(subjectRefInput.trim()); setPage(1); }}
          >
            <Input
              placeholder="Filter by code or name prefix (literal)..."
              value={searchInput}
              onChange={(e) => setSearchInput(e.target.value)}
              className="flex-1"
              aria-label="Filter verdicts"
            />
            <Input
              placeholder="Filter by subjectRef UUID (exact)..."
              value={subjectRefInput}
              onChange={(e) => setSubjectRefInput(e.target.value)}
              className="flex-1"
              aria-label="Filter verdicts by subject"
            />
            <Button type="submit" variant="outline">Search</Button>
            {(search || subjectRef) && (
              <Button type="button" variant="ghost" onClick={() => { setSearch(''); setSearchInput(''); setSubjectRef(''); setSubjectRefInput(''); setPage(1); }}>Clear</Button>
            )}
          </form>
          {subjectRef && (
            <p className="mt-2 text-xs text-muted-foreground">Showing verdicts on subject <span className="font-mono">{subjectRef.slice(0, 8)}…</span> (exact opaque match).</p>
          )}
        </CardContent>
      </Card>

      <Card>
        <CardHeader><CardTitle>Verdicts — byte/codepoint order, page {page} of {totalPages} ({total} total)</CardTitle></CardHeader>
        <CardContent className="p-0">
          {isLoading ? (
            <div className="p-6 space-y-4"><Skeleton className="h-16 w-full" /><Skeleton className="h-16 w-full" /><Skeleton className="h-16 w-full" /></div>
          ) : error ? (
            <div className="p-12 text-center space-y-3">
              <div className="text-6xl">⚠️</div>
              <h3 className="text-lg font-semibold text-red-600">Error Loading Verdicts</h3>
              <p className="text-sm text-muted-foreground">{formatSelectionApiError(error)}</p>
              {apiError && (
                <div className="flex flex-wrap gap-2 justify-center">
                  <Badge variant="outline">code: {apiError.code}</Badge>
                  <Badge variant="outline">status: {apiError.status}</Badge>
                  {apiError.code === 'unauthorized' && <Badge variant="secondary">401 — check OIDC or VITE_DEV_TENANT_ID</Badge>}
                  {apiError.code === 'tenant_scope' && <Badge variant="secondary">403 tenant_scope — wrong tenant</Badge>}
                  {apiError.code === 'rate_limited' && <Badge variant="secondary">429 — retry next window</Badge>}
                </div>
              )}
              <Button variant="outline" onClick={() => queryClient.invalidateQueries({ queryKey: ['selection-verdicts'] })}>
                <RefreshCw className="h-4 w-4 mr-2" /> Retry
              </Button>
            </div>
          ) : verdicts.length === 0 ? (
            <div className="p-12 text-center space-y-3">
              <div className="text-6xl">⚖️</div>
              <h3 className="text-xl font-bold">{(search || subjectRef) ? 'No Results Found' : 'No Verdicts Yet'}</h3>
              <p className="text-muted-foreground">
                {(search || subjectRef)
                  ? 'Search is a literal prefix on code or name; subject is an exact opaque UUID. Try a different filter.'
                  : 'Record the first breeder verdict — advance, reject, hold, or release.'}
              </p>
              {!(search || subjectRef) && (
                <Button asChild><Link to="/selections/new">New Verdict</Link></Button>
              )}
            </div>
          ) : (
            <>
              <div className="overflow-x-auto">
                <table className="w-full" style={{ minWidth: '800px' }}>
                  <thead className="bg-muted/50 border-b">
                    <tr>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Code</th>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Name</th>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Decision</th>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Subject</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y">
                    {verdicts.map((v) => (
                      <tr key={v.publicId} className="hover:bg-muted/30">
                        <td className="px-4 py-3">
                          <Link to={`/selections/${v.publicId}`} className="font-mono font-medium text-primary hover:underline">
                            {v.code}
                          </Link>
                          {v.replayed && <Badge variant="secondary" className="ml-2">replayed</Badge>}
                        </td>
                        <td className="px-4 py-3 text-sm">{v.name}</td>
                        <td className="px-4 py-3">
                          <Badge className={DECISION_STYLES[v.decision] ?? ''}>{v.decision}</Badge>
                        </td>
                        <td className="px-4 py-3 text-xs font-mono truncate max-w-[180px]" title={v.subjectRef}>{v.subjectRef.slice(0, 8)}…</td>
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

      <Card><CardContent className="p-4 text-xs text-muted-foreground">Contract: POST /api/v2/breeding/selections (code+name+subjectRef+decision, idempotencyKey, publicId UUIDv7). GET order is byte/codepoint; search is LIKE-escaped literal prefix. Subjects are opaque UUIDs — never resolved. No update or delete exists. Detail links carry the UUIDv7 publicId. Errors: 401 unauthorized, 403 tenant_scope/not_writer, 409 idempotency_conflict, 422 invalid_input, 429 rate_limited, 413 body limit 16 KiB, 503 not_ready.</CardContent></Card>
    </div>
  );
}
