/**
 * Germplasm — cell-owned accession registry.
 * Frozen contract: `cell-shard-backend/boundary-germplasm/openapi/germplasm-v1.json`.
 * This page speaks only the germplasm boundary (no BrAPI, no apiClient).
 * The registry is append-only: there is no update or delete in the contract,
 * so this page offers none. Accession numbers are curator-assigned and unique
 * per tenant; pedigree refs are opaque plain strings, never resolved.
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
  GermplasmApiError,
  formatGermplasmApiError,
  isRetryableGermplasmError,
  listGermplasmAccessions,
} from '@/capabilities/plant-breeding/germplasm/data/germplasmAccessions';

export function Germplasm() {
  const [searchParams] = useSearchParams();
  const [navParams] = useState(() => new URLSearchParams(searchParams.toString()));
  const [page, setPage] = useState(1);
  const [search, setSearch] = useState(() => readNavParam(navParams, 'search'));
  const [genus, setGenus] = useState(() => readNavParam(navParams, 'genus'));
  const [species, setSpecies] = useState(() => readNavParam(navParams, 'species'));
  const [origin, setOrigin] = useState(() => readNavParam(navParams, 'origin'));
  const [searchInput, setSearchInput] = useState(() => readNavParam(navParams, 'search'));
  const [genusInput, setGenusInput] = useState(() => readNavParam(navParams, 'genus'));
  const [speciesInput, setSpeciesInput] = useState(() => readNavParam(navParams, 'species'));
  const [originInput, setOriginInput] = useState(() => readNavParam(navParams, 'origin'));
  const queryClient = useQueryClient();
  const pageSize = 20;

  const { data, isLoading, error, isFetching } = useQuery({
    queryKey: ['germplasm-accessions', search, genus, species, origin, page],
    queryFn: () =>
      listGermplasmAccessions({
        search: search || undefined,
        genus: genus || undefined,
        species: species || undefined,
        originCountry: origin || undefined,
        page,
        pageSize,
      }),
    // Same predicate as the registration form: retry only transport/not-ready
    // failures. The TanStack default would re-fire 401/403/422 and — worse —
    // hammer the identity-keyed 429 budget this page already warns about.
    retry: (count, err) => isRetryableGermplasmError(err) && count < 2,
  });

  const accessions = data?.data ?? [];
  const total = data?.pagination.total ?? 0;
  const totalPages = Math.max(1, Math.ceil(total / pageSize));
  const apiError = error instanceof GermplasmApiError ? error : null;

  const onSearch = (e: React.FormEvent) => {
    e.preventDefault();
    setSearch(searchInput.trim());
    setGenus(genusInput.trim());
    setSpecies(speciesInput.trim());
    setOrigin(originInput.trim().toUpperCase());
    setPage(1);
  };

  const clearFilters = () => {
    setSearch('');
    setGenus('');
    setSpecies('');
    setOrigin('');
    setSearchInput('');
    setGenusInput('');
    setSpeciesInput('');
    setOriginInput('');
    setPage(1);
  };

  return (
    <div className="space-y-4 lg:space-y-6 animate-fade-in">
      <div className="flex flex-col sm:flex-row items-start sm:items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl lg:text-3xl font-bold">Germplasm</h1>
          <p className="text-muted-foreground mt-1">Accession passports — curator-numbered, tenant-isolated, append-only</p>
        </div>
        <Button asChild>
          <Link to="/germplasm/new">New Accession</Link>
        </Button>
      </div>

      <Card>
        <CardContent className="p-4">
          <form className="flex flex-col lg:flex-row gap-3" onSubmit={onSearch}>
            <Input
              placeholder="Filter by accession number or name substring (literal)..."
              value={searchInput}
              onChange={(e) => setSearchInput(e.target.value)}
              className="flex-1"
              aria-label="Filter accessions"
            />
            <Input
              placeholder="Genus exact..."
              value={genusInput}
              onChange={(e) => setGenusInput(e.target.value)}
              className="lg:max-w-[180px]"
              aria-label="Filter by genus"
            />
            <Input
              placeholder="Species exact..."
              value={speciesInput}
              onChange={(e) => setSpeciesInput(e.target.value)}
              className="lg:max-w-[180px]"
              aria-label="Filter by species"
            />
            <Input
              placeholder="Origin ISO3 exact..."
              value={originInput}
              onChange={(e) => setOriginInput(e.target.value)}
              className="lg:max-w-[150px]"
              aria-label="Filter by origin country"
            />
            <Button type="submit" variant="outline">Search</Button>
            {(search || genus || species || origin) && (
              <Button type="button" variant="ghost" onClick={clearFilters}>Clear</Button>
            )}
          </form>
        </CardContent>
      </Card>

      <div className="grid grid-cols-2 lg:grid-cols-4 gap-4">
        <Card><CardContent className="p-4 text-center"><div className="text-3xl font-bold text-primary">{total}</div><div className="text-sm text-muted-foreground">Total Accessions {isFetching && <span className="animate-pulse">·</span>}</div></CardContent></Card>
        <Card><CardContent className="p-4 text-center"><div className="text-3xl font-bold">number</div><div className="text-sm text-muted-foreground">Curator-assigned identity</div></CardContent></Card>
        <Card><CardContent className="p-4 text-center"><div className="text-3xl font-bold">MCPD</div><div className="text-sm text-muted-foreground">Passport core</div></CardContent></Card>
        <Card><CardContent className="p-4 text-center"><div className="text-3xl font-bold">RLS</div><div className="text-sm text-muted-foreground">Tenant-isolated</div></CardContent></Card>
      </div>

      <Card>
        <CardHeader><CardTitle>Accessions — byte/codepoint order, page {page} of {totalPages}</CardTitle></CardHeader>
        <CardContent className="p-0">
          {isLoading ? (
            <div className="p-6 space-y-4"><Skeleton className="h-16 w-full" /><Skeleton className="h-16 w-full" /><Skeleton className="h-16 w-full" /></div>
          ) : error ? (
            <div className="p-12 text-center space-y-3">
              <div className="text-6xl">⚠️</div>
              <h3 className="text-lg font-semibold text-red-600">Error Loading Accessions</h3>
              <p className="text-sm text-muted-foreground">{formatGermplasmApiError(error)}</p>
              {apiError && (
                <div className="flex flex-wrap gap-2 justify-center">
                  <Badge variant="outline">code: {apiError.code}</Badge>
                  <Badge variant="outline">status: {apiError.status}</Badge>
                  {apiError.code === 'unauthorized' && <Badge variant="secondary">401 — check OIDC or VITE_DEV_TENANT_ID</Badge>}
                  {apiError.code === 'tenant_scope' && <Badge variant="secondary">403 tenant_scope — wrong tenant</Badge>}
                  {apiError.code === 'rate_limited' && <Badge variant="secondary">429 — retry next window</Badge>}
                </div>
              )}
              <Button variant="outline" onClick={() => queryClient.invalidateQueries({ queryKey: ['germplasm-accessions'] })}>
                <RefreshCw className="h-4 w-4 mr-2" /> Retry
              </Button>
            </div>
          ) : accessions.length === 0 ? (
            <div className="p-12 text-center space-y-3">
              <div className="text-6xl">🌱</div>
              <h3 className="text-xl font-bold">{search || genus || species || origin ? 'No Results Found' : 'No Accessions Yet'}</h3>
              <p className="text-muted-foreground">
                {search || genus || species || origin
                  ? 'Search is a literal substring on number or name; genus/species/origin are exact. Try a different filter.'
                  : 'Register the first accession — its number is unique per tenant and never overwritten.'}
              </p>
              {!search && !genus && !species && !origin && (
                <Button asChild><Link to="/germplasm/new">Register First Accession</Link></Button>
              )}
            </div>
          ) : (
            <>
              <div className="overflow-x-auto">
                <table className="w-full" style={{ minWidth: '900px' }}>
                  <thead className="bg-muted/50 border-b">
                    <tr>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Accession Number</th>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Name</th>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Taxonomy</th>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Origin</th>
                      <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase">Pedigree Refs</th>
                      <th className="px-4 py-3 text-right text-xs font-medium text-muted-foreground uppercase">Cross</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y">
                    {accessions.map((a) => (
                      <tr key={a.publicId} className="hover:bg-muted/30">
                        <td className="px-4 py-3">
                          <Link to={`/germplasm/${a.publicId}`} className="font-mono font-medium text-primary hover:underline">
                            {a.accessionNumber}
                          </Link>
                          {a.replayed && <Badge variant="secondary" className="ml-2">replayed</Badge>}
                        </td>
                        <td className="px-4 py-3 text-sm">{a.accessionName ?? '-'}</td>
                        <td className="px-4 py-3 text-sm italic">{a.genus} {a.species}{a.subtaxa ? ` ${a.subtaxa}` : ''}</td>
                        <td className="px-4 py-3 text-sm font-mono">{a.originCountry ?? '-'}</td>
                        <td className="px-4 py-3 text-xs font-mono truncate max-w-[200px]" title={a.pedigreeRefs.join(', ')}>
                          {a.pedigreeRefs.length > 0 ? `${a.pedigreeRefs.length} ref${a.pedigreeRefs.length === 1 ? '' : 's'}` : '-'}
                        </td>
                        <td className="px-4 py-3 text-right whitespace-nowrap">
                          <CopyButton value={a.publicId} label={`public ID of ${a.accessionNumber}`} />
                          <Button variant="link" size="sm" asChild>
                            <Link to={`/crosses/new?femaleParent=${encodeURIComponent(a.publicId)}`}>Use as parent</Link>
                          </Button>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
              <div className="px-6 py-4 border-t flex items-center justify-between">
                <div className="text-sm text-muted-foreground">Page {page} of {totalPages} ({total} total) — ordered by number, literal prefix search</div>
                <div className="flex gap-2">
                  <Button variant="outline" size="sm" onClick={() => setPage((p) => Math.max(1, p - 1))} disabled={page === 1}>Previous</Button>
                  <Button variant="outline" size="sm" onClick={() => setPage((p) => p + 1)} disabled={page >= totalPages}>Next</Button>
                </div>
              </div>
            </>
          )}
        </CardContent>
      </Card>

      <Card><CardContent className="p-4 text-xs text-muted-foreground">Contract: POST /api/v2/germplasm/accessions (accessionNumber+genus+species, optional MCPD passport, idempotencyKey, publicId UUIDv7). GET order is byte/codepoint on the accession number; search is LIKE-escaped literal prefix on number OR name; genus/species are exact. Detail links carry the UUIDv7 publicId (route parameter name preserved). No update or delete exists — the registry is append-only. Errors: 401 unauthorized, 403 tenant_scope/not_writer, 409 idempotency_conflict, 422 invalid_input (bad number, reused number, bad MCPD field), 429 rate_limited, 413 body limit 16 KiB, 503 not_ready.</CardContent></Card>
    </div>
  );
}
