/**
 * Germplasm Search Page — Rust-first discovery with an explicit legacy boundary.
 *
 * Ownership (see bijmantra-germplasm-search-migration-matrix.csv):
 * - RUST owns core discovery on this page: literal-substring text search,
 *   exact species/origin filters, filter value lists, pagination + total,
 *   and canonical identity. Contract: the frozen Rust germplasm boundary
 *   (`/api/v2/germplasm/accessions*`), spoken through the cell client —
 *   never through `apiClient.germplasmSearchService`.
 * - PYTHON retains what Rust has no model for: trait search/filter/display,
 *   collections, statistics, comparison, and all Reevu backend grounding.
 *   This page renders no traits and offers no collection control; those
 *   Python endpoints stay for their own consumers and are not called here.
 *
 * Known semantic differences vs the legacy Python search (documented, not
 * hidden): Rust matching is a case-insensitive literal substring (LIKE
 * metacharacters escaped); Python was likewise case-insensitive, so the
 * migration preserves search semantics.
 *
 * Identity: every rendered result keys on the Rust `publicId` (UUIDv7) plus
 * the curator-assigned accession number. No legacy integer IDs appear.
 */
import { useMemo, useState } from 'react'
import { Link } from 'react-router-dom'
import { useQuery } from '@tanstack/react-query'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { Button } from '@/components/ui/button'
import { Badge } from '@/components/ui/badge'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Checkbox } from '@/components/ui/checkbox'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { ScrollArea } from '@/components/ui/scroll-area'
import { Skeleton } from '@/components/ui/skeleton'
import { Alert, AlertDescription } from '@/components/ui/alert'
import { Search, Leaf, MapPin, Dna, Star, Download, Plus, Eye, SlidersHorizontal, X, AlertCircle, RefreshCw } from 'lucide-react'
import {
  formatGermplasmApiError,
  getGermplasmFilterValues,
  GermplasmApiError,
  listGermplasmAccessions,
} from '@/capabilities/plant-breeding/germplasm/data/germplasmAccessions'
import { usePublishReevuTaskContext } from '@/platform/ai-runtime/usePublishReevuTaskContext'

interface GermplasmResult {
  id: string
  name: string
  accession: string
  species: string
  subspecies?: string
  origin: string
  traits: string[]
  status: string
  collection: string
  year?: number
}

interface Filters {
  species: string[]
  origins: string[]
  collections: string[]
  traits: string[]
}

const PAGE_SIZE = 20

export function GermplasmSearch() {
  const [searchQuery, setSearchQuery] = useState('')
  const [selectedItems, setSelectedItems] = useState<string[]>([])
  const [showFilters, setShowFilters] = useState(false)
  const [filters, setFilters] = useState({ species: 'all', origin: 'all' })
  const [page, setPage] = useState(1)

  // Rust-owned discovery reads (tenant-scoped, RLS-enforced server-side).
  const { data: searchData, isLoading: searchLoading, error: searchError, refetch: refetchSearch } = useQuery({
    queryKey: ['germplasm-search-rust', searchQuery, filters, page],
    queryFn: () => listGermplasmAccessions({
      search: searchQuery || undefined,
      species: filters.species !== 'all' ? filters.species : undefined,
      originCountry: filters.origin !== 'all' ? filters.origin : undefined,
      page,
      pageSize: PAGE_SIZE,
    }),
    retry: 1,
  })

  // Rust-owned filter value lists (live distinct tenant values, no cache).
  const { data: filterValues } = useQuery({
    queryKey: ['germplasm-search-rust-filters'],
    queryFn: () => getGermplasmFilterValues(),
    retry: 1,
  })

  // Adapt Rust passport records to the page row shape. Identity stays
  // canonical (publicId + accessionNumber). Traits have no Rust model, so
  // rows carry none — the badge row below renders empty by design.
  const results: GermplasmResult[] = useMemo(
    () => (searchData?.data ?? []).map((a) => ({
      id: a.publicId,
      name: a.accessionName ?? a.accessionNumber,
      accession: a.accessionNumber,
      species: a.species,
      subspecies: a.subtaxa,
      origin: a.originCountry ?? 'Unknown',
      traits: [],
      status: a.biologicalStatus ?? 'Active',
      collection: a.instituteCode ?? 'Unassigned collection',
      year: a.acquisitionDate ? Number(a.acquisitionDate.slice(0, 4)) : undefined,
    })),
    [searchData],
  )
  const total = searchData?.pagination.total ?? 0
  const totalPages = Math.max(1, Math.ceil(total / PAGE_SIZE))
  const filterOptions: Filters = {
    species: filterValues?.species ?? [],
    origins: filterValues?.origins ?? [],
    collections: [],
    traits: [],
  }

  const selectedResults = useMemo(
    () => results.filter(item => selectedItems.includes(item.id)),
    [results, selectedItems],
  )

  const reevuTaskContext = useMemo(() => ({
    entity_type: 'germplasm',
    selected_entity_ids: selectedItems,
    active_filters: {
      ...(searchQuery ? { search: searchQuery } : {}),
      ...(filters.species !== 'all' ? { species: filters.species } : {}),
      ...(filters.origin !== 'all' ? { origin: filters.origin } : {}),
    },
    visible_columns: ['name', 'accession', 'species', 'origin', 'collection', 'traits'],
    attached_context: selectedResults.map(item => ({
      kind: 'germplasm',
      entity_id: item.id,
      label: item.name,
      metadata: {
        accession: item.accession,
        species: item.species,
        collection: item.collection,
      },
    })),
  }), [filters.origin, filters.species, searchQuery, selectedItems, selectedResults])

  usePublishReevuTaskContext(reevuTaskContext)

  const toggleSelect = (id: string) => {
    setSelectedItems(prev => prev.includes(id) ? prev.filter(i => i !== id) : [...prev, id])
  }

  const applySearch = (value: string) => {
    setSearchQuery(value)
    setPage(1)
  }

  const applyFilters = (next: { species: string; origin: string }) => {
    setFilters(next)
    setPage(1)
  }

  if (searchLoading) {
    return (
      <div className="space-y-6">
        <Skeleton className="h-10 w-64" />
        <Skeleton className="h-20" />
        <Skeleton className="h-96" />
      </div>
    )
  }

  const apiError = searchError instanceof GermplasmApiError ? searchError : null

  return (
    <div className="space-y-6">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-3xl font-bold flex items-center gap-2">
            <Search className="h-8 w-8 text-primary" />
            Germplasm Search
          </h1>
          <p className="text-muted-foreground mt-1">Search and discover genetic resources</p>
        </div>
        <div className="flex gap-2">
          {selectedItems.length > 0 && (
            <>
              <Button variant="outline"><Plus className="h-4 w-4 mr-2" />Add to List ({selectedItems.length})</Button>
              <Button variant="outline"><Download className="h-4 w-4 mr-2" />Export</Button>
            </>
          )}
        </div>
      </div>

      {searchError && (
        <Alert variant="destructive">
          <AlertCircle className="h-4 w-4" />
          <AlertDescription className="flex items-center gap-2">
            Failed to load germplasm data. {apiError ? formatGermplasmApiError(apiError) : 'Please try again.'}
            <Button variant="outline" size="sm" onClick={() => refetchSearch()}>
              <RefreshCw className="h-4 w-4 mr-2" />Retry
            </Button>
          </AlertDescription>
        </Alert>
      )}

      {/* Search Bar */}
      <Card>
        <CardContent className="p-4">
          <div className="flex items-center gap-4">
            <div className="relative flex-1">
              <Search className="absolute left-3 top-1/2 -translate-y-1/2 h-5 w-5 text-muted-foreground" />
              <Label htmlFor="search-germplasm" className="sr-only">Search</Label>
              <Input
                id="search-germplasm"
                placeholder="Search by name or accession..."
                value={searchQuery}
                onChange={(e) => applySearch(e.target.value)}
                className="pl-12 h-12 text-lg"
              />
            </div>
            <Button variant="outline" onClick={() => setShowFilters(!showFilters)}>
              <SlidersHorizontal className="h-4 w-4 mr-2" />Filters
              {Object.values(filters).some(f => f !== 'all') && <Badge variant="secondary" className="ml-2">Active</Badge>}
            </Button>
          </div>

          {/* Filters Panel — Rust-owned species/origin only. Collection and
              trait filtering remain Python capabilities with no Rust model,
              so this page offers no controls for them. */}
          {showFilters && (
            <div className="mt-4 pt-4 border-t grid grid-cols-1 md:grid-cols-2 lg:grid-cols-4 gap-4">
              <div className="space-y-2">
                <label className="text-sm font-medium">Species</label>
                <Select value={filters.species} onValueChange={(v) => applyFilters({ ...filters, species: v })}>
                  <SelectTrigger><SelectValue /></SelectTrigger>
                  <SelectContent>
                    <SelectItem value="all">All Species</SelectItem>
                    {filterOptions.species.map(s => <SelectItem key={s} value={s}>{s}</SelectItem>)}
                  </SelectContent>
                </Select>
              </div>
              <div className="space-y-2">
                <label className="text-sm font-medium">Country of Origin</label>
                <Select value={filters.origin} onValueChange={(v) => applyFilters({ ...filters, origin: v })}>
                  <SelectTrigger><SelectValue /></SelectTrigger>
                  <SelectContent>
                    <SelectItem value="all">All Countries</SelectItem>
                    {filterOptions.origins.map(o => <SelectItem key={o} value={o}>{o}</SelectItem>)}
                  </SelectContent>
                </Select>
              </div>
              <div className="flex items-end">
                <Button variant="ghost" onClick={() => applyFilters({ species: 'all', origin: 'all' })}>
                  <X className="h-4 w-4 mr-2" />Clear Filters
                </Button>
              </div>
            </div>
          )}
        </CardContent>
      </Card>

      {/* Results */}
      <Card>
        <CardHeader>
          <div className="flex items-center justify-between">
            <div>
              <CardTitle>Search Results</CardTitle>
              <CardDescription>{total} germplasm found · page {page} of {totalPages}</CardDescription>
            </div>
            <div className="flex items-center gap-2">
              {selectedItems.length > 0 && (
                <Button variant="ghost" size="sm" onClick={() => setSelectedItems([])}>Clear Selection</Button>
              )}
              <Button variant="outline" size="sm" disabled={page <= 1} onClick={() => setPage((p) => Math.max(1, p - 1))}>Previous</Button>
              <Button variant="outline" size="sm" disabled={page >= totalPages} onClick={() => setPage((p) => p + 1)}>Next</Button>
            </div>
          </div>
        </CardHeader>
        <CardContent>
          <ScrollArea className="h-[500px]">
            <div className="space-y-3">
              {results.length === 0 ? (
                <div className="p-12 text-center space-y-3">
                  <div className="text-6xl">🌱</div>
                  <h3 className="text-xl font-bold">No Results Found</h3>
                  <p className="text-muted-foreground">
                    Search is a case-insensitive literal substring on number or name;
                    species/origin are exact. Try a different filter.
                  </p>
                </div>
              ) : results.map((item) => (
                <div key={item.id} className={`flex items-center gap-4 p-4 border rounded-lg cursor-pointer transition-colors ${selectedItems.includes(item.id) ? 'border-primary bg-primary/5' : 'hover:bg-muted/50'}`} onClick={() => toggleSelect(item.id)}>
                  <Checkbox checked={selectedItems.includes(item.id)} />
                  <div className="p-3 bg-green-100 dark:bg-green-900/30 rounded-lg">
                    <Leaf className="h-6 w-6 text-green-600 dark:text-green-400" />
                  </div>
                  <div className="flex-1">
                    <div className="flex items-center gap-2">
                      <h3 className="font-semibold">{item.name}</h3>
                      <Link
                        to={`/germplasm/${item.id}`}
                        onClick={(e) => e.stopPropagation()}
                        className="font-mono text-sm text-primary hover:underline"
                      >
                        <Badge variant="outline">{item.accession}</Badge>
                      </Link>
                    </div>
                    <div className="flex items-center gap-4 text-sm text-muted-foreground mt-1">
                      <span className="flex items-center gap-1"><Dna className="h-3 w-3" />{item.species}</span>
                      <span className="flex items-center gap-1"><MapPin className="h-3 w-3" />{item.origin}</span>
                      <span>{item.collection}</span>
                    </div>
                    <div className="flex gap-1 mt-2">
                      {item.traits.map((trait, i) => <Badge key={i} variant="secondary" className="text-xs">{trait}</Badge>)}
                    </div>
                  </div>
                  <div className="flex gap-2">
                    <Button variant="ghost" size="icon" aria-label="Add to favorites"><Star className="h-4 w-4" /></Button>
                    <Button variant="ghost" size="icon" aria-label="View details"><Eye className="h-4 w-4" /></Button>
                  </div>
                </div>
              ))}
            </div>
          </ScrollArea>
        </CardContent>
      </Card>
    </div>
  )
}
