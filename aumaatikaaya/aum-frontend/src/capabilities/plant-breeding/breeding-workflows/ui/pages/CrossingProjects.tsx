/**
 * Crossing Projects — cell-owned project registry.
 * Frozen contract: `cell-shard-backend/boundary-breeding/openapi/breeding-v1.json`.
 * This page speaks only the breeding boundary (no BrAPI, no apiClient).
 * Projects gate cross creation in-tenant. The registry is append-only: no
 * update, delete, status transitions, or crop taxonomy exist, so none is
 * offered. A cross naming a project is the execution evidence — never a
 * status change.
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
import { Textarea } from '@/components/ui/textarea';
import { RefreshCw } from 'lucide-react';
import { toast } from 'sonner';
import {
  BreedingApiError,
  createBreedingProject,
  formatBreedingApiError,
  isRetryableBreedingError,
  listBreedingProjects,
} from '@/capabilities/plant-breeding/breeding-workflows/data/breedingCrosses';

export function CrossingProjects() {
  const [search, setSearch] = useState('');
  const [searchInput, setSearchInput] = useState('');
  const [page, setPage] = useState(1);
  const [code, setCode] = useState('');
  const [name, setName] = useState('');
  const [description, setDescription] = useState('');
  const [crossingYear, setCrossingYear] = useState('');
  const [saved, setSaved] = useState<{ publicId: string; code: string; replayed: boolean } | null>(null);
  const queryClient = useQueryClient();
  const pageSize = 20;

  const { data, isLoading, error, isFetching } = useQuery({
    queryKey: ['breeding-projects', search, page],
    queryFn: () => listBreedingProjects({ search: search || undefined, page, pageSize }),
  });

  const projects = data?.data ?? [];
  const total = data?.pagination.total ?? 0;
  const totalPages = Math.max(1, Math.ceil(total / pageSize));
  const apiError = error instanceof BreedingApiError ? error : null;

  const mutation = useMutation({
    mutationFn: () => {
      const year = crossingYear.trim() === '' ? undefined : Number(crossingYear);
      if (year !== undefined && (!Number.isInteger(year) || year < 1900 || year > 2100)) {
        throw new BreedingApiError('invalid_input', 'Crossing year must be an integer 1900..2100.', 422);
      }
      return createBreedingProject({
        code,
        name,
        description: description || undefined,
        crossingYear: year,
      });
    },
    retry: (count, err) => isRetryableBreedingError(err) && count < 2,
    onSuccess: (res) => {
      setSaved({ publicId: res.publicId, code: res.code, replayed: res.replayed });
      toast.success(res.replayed ? `Project replayed: ${res.publicId}` : `Project recorded: ${res.code}`);
      queryClient.invalidateQueries({ queryKey: ['breeding-projects'] });
      queryClient.invalidateQueries({ queryKey: ['breeding-projects-for-cross'] });
      setCode(''); setName(''); setDescription(''); setCrossingYear('');
    },
    onError: (err: unknown) => toast.error(formatBreedingApiError(err)),
  });

  return (
    <div className="space-y-6 animate-fade-in">
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl lg:text-3xl font-bold">Crossing Projects</h1>
          <p className="text-muted-foreground mt-1">Project registry — every cross names one project in-tenant{isFetching && <span className="animate-pulse"> ·</span>}</p>
        </div>
        <Button variant="outline" asChild><Link to="/crosses">Crosses →</Link></Button>
      </div>

      <Card>
        <CardHeader>
          <CardTitle>New Project</CardTitle>
          <CardDescription>Code unique per tenant, append-only, idempotent by key</CardDescription>
        </CardHeader>
        <CardContent className="space-y-4">
          <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
            <div className="space-y-2">
              <Label htmlFor="project-code">Code *</Label>
              <Input id="project-code" value={code} onChange={(e) => setCode(e.target.value)} placeholder="e.g., RABI-2024" className="font-mono" />
            </div>
            <div className="space-y-2">
              <Label htmlFor="project-name">Name *</Label>
              <Input id="project-name" value={name} onChange={(e) => setName(e.target.value)} placeholder="e.g., Rainfed Rice Crosses" />
            </div>
          </div>
          <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
            <div className="space-y-2">
              <Label htmlFor="project-description">Description</Label>
              <Textarea id="project-description" value={description} onChange={(e) => setDescription(e.target.value)} rows={2} placeholder="Optional (≤1000)" />
            </div>
            <div className="space-y-2">
              <Label htmlFor="crossing-year">Crossing Year</Label>
              <Input id="crossing-year" value={crossingYear} onChange={(e) => setCrossingYear(e.target.value)} placeholder="2024 (1900..2100)" inputMode="numeric" />
              <p className="text-xs text-muted-foreground">Temporal identity beyond the year is deferred by the contract.</p>
            </div>
          </div>
          <Button onClick={() => mutation.mutate()} disabled={!code.trim() || !name.trim() || mutation.isPending}>
            {mutation.isPending ? 'Recording...' : 'Record Project'}
          </Button>
          {mutation.isPending && <p className="text-sm text-muted-foreground animate-pulse" aria-live="polite">Loading — registering project...</p>}
          {mutation.isError && (
            <div className="rounded-lg border border-red-200 bg-red-50 p-3 text-red-900 dark:border-red-900/40 dark:bg-red-950/40 dark:text-red-100" role="alert">
              <p className="text-sm font-medium">{formatBreedingApiError(mutation.error)}</p>
              {mutation.error instanceof BreedingApiError && (
                <div className="mt-2 flex flex-wrap gap-2">
                  <Badge variant="outline">code: {(mutation.error as BreedingApiError).code}</Badge>
                  <Badge variant="outline">status: {(mutation.error as BreedingApiError).status}</Badge>
                  {(mutation.error as BreedingApiError).code === 'invalid_input' && <Badge variant="secondary">422 — reused code or bad field/year</Badge>}
                  {(mutation.error as BreedingApiError).code === 'idempotency_conflict' && <Badge variant="secondary">409 — replay requires the original payload</Badge>}
                </div>
              )}
            </div>
          )}
          {saved && !mutation.isPending && !mutation.isError && (
            <div className="rounded-lg border border-emerald-200 bg-emerald-50 p-3 text-emerald-900 dark:border-emerald-900/40 dark:bg-emerald-950/40 dark:text-emerald-100" role="status">
              <div className="flex flex-wrap items-center gap-2">
                <Badge className="bg-emerald-600 text-white">{saved.replayed ? 'Replayed' : 'Recorded'}</Badge>
                <span className="font-mono text-sm">{saved.code} → {saved.publicId}</span>
              </div>
            </div>
          )}
        </CardContent>
      </Card>

      <Card>
        <CardContent className="p-4">
          <form
            className="flex flex-col sm:flex-row gap-3"
            onSubmit={(e) => { e.preventDefault(); setSearch(searchInput.trim()); setPage(1); }}
          >
            <Input
              placeholder="Filter by code or name prefix (literal)..."
              value={searchInput}
              onChange={(e) => setSearchInput(e.target.value)}
              className="flex-1"
              aria-label="Filter projects"
            />
            <Button type="submit" variant="outline">Search</Button>
            {search && (
              <Button type="button" variant="ghost" onClick={() => { setSearch(''); setSearchInput(''); setPage(1); }}>Clear</Button>
            )}
          </form>
        </CardContent>
      </Card>

      <Card>
        <CardHeader><CardTitle>Projects — page {page} of {totalPages} ({total} total)</CardTitle></CardHeader>
        <CardContent className="p-0">
          {isLoading ? (
            <div className="p-6 space-y-4"><Skeleton className="h-12 w-full" /><Skeleton className="h-12 w-full" /></div>
          ) : error ? (
            <div className="p-12 text-center space-y-3">
              <div className="text-6xl">⚠️</div>
              <h3 className="text-lg font-semibold text-red-600">Error Loading Projects</h3>
              <p className="text-sm text-muted-foreground">{formatBreedingApiError(error)}</p>
              {apiError && (
                <div className="flex flex-wrap gap-2 justify-center">
                  <Badge variant="outline">code: {apiError.code}</Badge>
                  <Badge variant="outline">status: {apiError.status}</Badge>
                </div>
              )}
              <Button variant="outline" onClick={() => queryClient.invalidateQueries({ queryKey: ['breeding-projects'] })}>
                <RefreshCw className="h-4 w-4 mr-2" /> Retry
              </Button>
            </div>
          ) : projects.length === 0 ? (
            <div className="p-12 text-center space-y-3">
              <div className="text-6xl">🌾</div>
              <h3 className="text-xl font-bold">No Projects Yet</h3>
              <p className="text-muted-foreground">Record the first project above — crosses gate on it.</p>
            </div>
          ) : (
            <>
              <div className="overflow-x-auto">
                <table className="w-full" style={{ minWidth: '700px' }}>
                  <thead className="bg-muted/50 border-b">
                    <tr>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Code</th>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Name</th>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Year</th>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Public ID</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y">
                    {projects.map((p) => (
                      <tr key={p.publicId} className="hover:bg-muted/30">
                        <td className="px-4 py-3 font-mono font-medium">{p.code} {p.replayed && <Badge variant="secondary" className="ml-2">replayed</Badge>}</td>
                        <td className="px-4 py-3 text-sm">{p.name}</td>
                        <td className="px-4 py-3 text-sm font-mono">{p.crossingYear ?? '-'}</td>
                        <td className="px-4 py-3 text-xs font-mono truncate max-w-[180px]" title={p.publicId}>{p.publicId}</td>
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
    </div>
  );
}
