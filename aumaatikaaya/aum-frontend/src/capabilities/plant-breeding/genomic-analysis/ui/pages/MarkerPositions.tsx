import { useState, type FormEvent } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { useSearchParams } from 'react-router-dom'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { apiClient } from '@/lib/api-client'
import { markerTsv, supportsMapDetails } from '../../data/markerTsv'
import type { CatalogLinkageGroup, CatalogMap, CatalogMarker } from '../../data/genomic-maps'

const selectClass = 'h-9 w-full rounded-md border border-input bg-background px-3 text-sm'

function exportMarkers(rows: CatalogMarker[], map?: CatalogMap, groups?: CatalogLinkageGroup[]) {
  const file = new Blob([markerTsv(rows, map, groups)],
    { type: 'text/tab-separated-values;charset=utf-8' })
  const href = URL.createObjectURL(file)
  const download = document.createElement('a')
  download.href = href
  download.download = map ? 'marker_positions_with_map.tsv' : 'marker_positions.tsv'
  download.click()
  URL.revokeObjectURL(href)
}

function MarkerForm({ map, groups }: { map: CatalogMap; groups: CatalogLinkageGroup[] }) {
  const queryClient = useQueryClient()
  const [groupName, setGroupName] = useState('')
  const choices = useQuery({
    queryKey: ['marker-variant-options'],
    queryFn: () => apiClient.genomicMapService.markerVariants(),
  })
  const save = useMutation({
    mutationFn: (data: { variant_id: string; linkage_group: string; position: number; unit: CatalogMap['unit'] }) =>
      apiClient.genomicMapService.registerMarker(map.mapDbId, data),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['brapi-markerpositions'] })
      void queryClient.invalidateQueries({ queryKey: ['brapi-linkage-groups', map.mapDbId] })
      void queryClient.invalidateQueries({ queryKey: ['brapi-maps'] })
    },
  })
  const selectedGroup = groups.find(row => row.linkageGroupName === groupName)
  const minimum = map.additionalInfo.coordinateOrigin

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (!selectedGroup || save.isPending) return
    const fields = new FormData(event.currentTarget)
    save.mutate({
      variant_id: String(fields.get('variant')).trim(),
      linkage_group: selectedGroup.linkageGroupName,
      position: Number(fields.get('position')),
      unit: map.unit,
    })
  }

  return <Card>
    <CardHeader><CardTitle>Record marker position</CardTitle></CardHeader>
    <CardContent>
      <form onSubmit={submit} className="space-y-3">
        <fieldset disabled={save.isPending} className="grid gap-3 sm:grid-cols-3">
          <div>
            <Label htmlFor="marker-group">Linkage group</Label>
            <select id="marker-group" className={selectClass} value={groupName} onChange={event => setGroupName(event.target.value)} required>
              <option value="">Choose a group</option>
              {groups.map(row => <option key={row.linkageGroupName}>{row.linkageGroupName}</option>)}
            </select>
          </div>
          <div>
            <Label htmlFor="marker-variant">Variant ID</Label>
            <Input id="marker-variant" name="variant" list="marker-variant-options" required />
            <datalist id="marker-variant-options">
              {choices.data?.map(variant => <option key={variant.id} value={variant.id}>{variant.name}</option>)}
            </datalist>
          </div>
          <div>
            <Label htmlFor="marker-coordinate">Position ({map.unit})</Label>
            <Input id="marker-coordinate" name="position" type="number" step={map.unit === 'bp' ? '1' : 'any'}
              min={minimum} max={selectedGroup?.additionalInfo.coordinateLimit} required />
          </div>
        </fieldset>
        {selectedGroup && <p className="text-sm text-muted-foreground">Allowed positions {minimum} to {selectedGroup.additionalInfo.coordinateLimit} {map.unit}</p>}
        {save.isError && <p role="alert" className="text-sm text-destructive">{save.error.message}</p>}
        {save.isSuccess && <p role="status" className="text-sm">Marker position saved.</p>}
        <Button type="submit" disabled={save.isPending || !selectedGroup}>{save.isPending ? 'Saving…' : 'Record marker position'}</Button>
      </form>
    </CardContent>
  </Card>
}

export function MarkerPositions() {
  const [parameters, setParameters] = useSearchParams()
  const mapId = parameters.get('map') ?? ''
  const page = Math.max(0, Number.parseInt(parameters.get('page') ?? '', 10) || 0)
  const [search, setSearch] = useState('')
  const maps = useQuery({
    queryKey: ['brapi-maps', 'marker-editor'],
    queryFn: () => apiClient.genomicMapService.getMaps({ pageSize: 1000 }),
  })
  const markers = useQuery({
    queryKey: ['brapi-markerpositions', mapId, page],
    queryFn: () => apiClient.genomicMapService.getMarkerPositions({ mapDbId: mapId || undefined, page, pageSize: 1000 }),
  })
  const map = maps.isSuccess ? maps.data.result.data.find(row => row.mapDbId === mapId) : undefined
  const linkage = useQuery({
    queryKey: ['brapi-linkage-groups', mapId],
    queryFn: () => apiClient.genomicMapService.getMapLinkageGroups(mapId, { pageSize: 100 }),
    enabled: !!map,
    retry: false,
  })
  const groups = linkage.isSuccess ? linkage.data.result.data : undefined
  // Check the entire response before applying a local search. Filtering must not hide a conflict.
  const verified = !!map && !!groups && markers.isSuccess && supportsMapDetails(markers.data.result.data, map, groups)
  const showRows = markers.isSuccess && (!mapId || verified)
  const filter = search.trim().toLowerCase()
  const rows = showRows ? markers.data.result.data.filter(row =>
    !filter || row.variantName.toLowerCase().includes(filter) || row.linkageGroupName.toLowerCase().includes(filter),
  ) : []
  const pages = markers.data?.metadata.pagination?.totalPages ?? 0
  function selectPage(index: number) {
    const next = new URLSearchParams(parameters)
    next.set('page', String(index))
    setParameters(next)
  }

  return <div className="space-y-5">
    <div className="flex flex-wrap items-center justify-between gap-3">
      <h1 className="text-2xl font-bold">Marker Positions</h1>
      <div className="flex flex-wrap gap-2">
        <Button variant="outline" disabled={!markers.isSuccess || !rows.length} onClick={() => exportMarkers(rows)}>Export TSV</Button>
        {map && <Button variant="outline" disabled={!verified || !rows.length} onClick={() => exportMarkers(rows, map, groups)}>
          Export TSV with map details
        </Button>}
      </div>
    </div>
    <div className="grid gap-3 sm:grid-cols-2">
      <div><Label htmlFor="marker-map">Genome map</Label>
        <select id="marker-map" className={selectClass} value={mapId} onChange={event => {
          const next = new URLSearchParams(parameters)
          next.delete('page')
          if (event.target.value) next.set('map', event.target.value)
          else next.delete('map')
          setParameters(next)
        }}>
          <option value="">All maps</option>
          {maps.data?.result.data.map(row => <option key={row.mapDbId} value={row.mapDbId}>{row.mapName} · {row.unit}</option>)}
        </select>
      </div>
      <div><Label htmlFor="marker-filter">Search marker or linkage group</Label>
        <Input id="marker-filter" value={search} onChange={event => setSearch(event.target.value)} />
      </div>
    </div>
    {maps.isError && <p role="alert" className="text-destructive">{maps.error.message}</p>}
    {mapId && maps.isSuccess && !map && <p role="status">The selected map is unavailable.</p>}
    {map && <p className="break-all text-sm text-muted-foreground">
      {map.type} · Origin {map.additionalInfo.coordinateOrigin} {map.unit} · {map.mapPUI} ·{' '}
      {map.additionalInfo.referenceSetName ?? (map.type === 'Genetic' ? 'Standalone genetic map' : 'Reference unavailable')}{map.additionalInfo.assemblyPUI && ` · ${map.additionalInfo.assemblyPUI}`}
    </p>}
    {map && linkage.isPending && <p role="status">Checking linkage groups…</p>}
    {map && (linkage.isError || (groups && markers.isSuccess && !verified)) && <div role="alert" className="space-y-2">
      <p>Cannot verify marker positions against the selected map’s linkage groups and coordinate limits.</p>
      <Button variant="outline" onClick={() => {
        void maps.refetch()
        void linkage.refetch()
        void markers.refetch()
      }}>Retry coordinate check</Button>
    </div>}
    {(pages > 1 || page > 0) && <nav aria-label="Marker pages" className="flex flex-wrap items-center gap-3 text-sm">
      <Button variant="outline" disabled={!page} onClick={() => selectPage(page - 1)}>Previous page</Button>
      <span>Page {page + 1} of {pages}. Search and exports cover this page only.</span>
      <Button variant="outline" disabled={page + 1 >= pages} onClick={() => selectPage(page + 1)}>Next page</Button>
    </nav>}
    {verified && map?.additionalInfo.accessScope === 'organization' && groups &&
      <MarkerForm key={map.mapDbId} map={map} groups={groups} />}
    {markers.isPending && <p role="status">Loading marker positions…</p>}
    {markers.isError && <div role="alert" className="space-y-2 text-destructive">
      <p>{markers.error.message}</p><Button variant="outline" onClick={() => void markers.refetch()}>Retry</Button>
    </div>}
    {showRows && <Card>
      <CardHeader><CardTitle>Recorded positions</CardTitle></CardHeader>
      <CardContent>
        {!rows.length && <p className="text-sm text-muted-foreground">No validated marker positions found.</p>}
        <Table>
          <TableHeader><TableRow>
            <TableHead>Marker</TableHead><TableHead>Map</TableHead><TableHead>Linkage group</TableHead><TableHead>Position</TableHead><TableHead>Reference sequence ID</TableHead>
          </TableRow></TableHeader>
          <TableBody>
            {rows.map(row => <TableRow key={row.additionalInfo.markerPositionDbId}>
              <TableCell className="font-medium">{row.variantName}</TableCell>
              <TableCell>{row.mapName}</TableCell>
              <TableCell>{row.linkageGroupName}</TableCell>
              <TableCell className="font-mono">{row.additionalInfo.coordinate} {row.additionalInfo.unit}</TableCell>
              <TableCell className="break-all font-mono text-xs">{row.additionalInfo.referenceDbId ?? '—'}</TableCell>
            </TableRow>)}
          </TableBody>
        </Table>
      </CardContent>
    </Card>}
  </div>
}
