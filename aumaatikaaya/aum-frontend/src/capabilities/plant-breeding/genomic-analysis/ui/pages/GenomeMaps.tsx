import { useState, type FormEvent } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Link } from 'react-router-dom'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle, DialogTrigger } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { apiClient } from '@/lib/api-client'
import type { CatalogMap, MapKind, NewCatalogMap } from '../../data/genomic-maps'

const selectClass = 'h-9 w-full rounded-md border border-input bg-background px-3 text-sm'
const mapScopes = {
  platform: 'Platform catalog',
  organization: 'Your organization',
  shared: 'Shared with your organization',
}

interface GroupDraft {
  id: string
  name: string
  reference: string
  limit: string
}

function emptyGroup(): GroupDraft {
  return { id: crypto.randomUUID(), name: '', reference: '', limit: '' }
}

function MapForm({ close }: { close: () => void }) {
  const queryClient = useQueryClient()
  const [kind, setKind] = useState<MapKind>('Physical')
  const [assembly, setAssembly] = useState('')
  const [groups, setGroups] = useState<GroupDraft[]>(() => [emptyGroup()])
  const assemblies = useQuery({
    queryKey: ['brapi-referencesets', 'map-editor'],
    queryFn: () => apiClient.referencesService.getReferenceSets({ pageSize: 1000 }),
  })
  const sequences = useQuery({
    queryKey: ['brapi-references', assembly, 'map-editor'],
    queryFn: () => apiClient.referencesService.getReferences({ referenceSetDbId: assembly, pageSize: 1000 }),
    enabled: kind === 'Physical' && !!assembly,
  })
  const save = useMutation({
    mutationFn: (map: NewCatalogMap) => apiClient.genomicMapService.createMap(map),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['brapi-maps'] })
      close()
    },
  })
  const available = assemblies.data?.result.data.filter(set =>
    set.assemblyPUI && set.additionalInfo?.accessScope === 'organization',
  ) ?? []

  function changeGroup(id: string, fields: Partial<GroupDraft>) {
    setGroups(current => current.map(group => group.id === id ? { ...group, ...fields } : group))
  }

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (save.isPending) return
    const fields = new FormData(event.currentTarget)
    save.mutate({
      name: String(fields.get('name')).trim(),
      map_pui: String(fields.get('identifier')).trim(),
      common_crop_name: String(fields.get('crop')).trim(),
      map_type: kind,
      unit: kind === 'Physical' ? 'bp' : 'cM',
      reference_set_id: assembly || undefined,
      source_uri: String(fields.get('source-uri') ?? '').trim() || undefined,
      source_sha256: String(fields.get('source-sha256') ?? '').trim() || undefined,
      groups: groups.map(group => ({
        name: group.name.trim(),
        ...(kind === 'Physical' ? { reference_id: group.reference } : { max_position: Number(group.limit) }),
      })),
    })
  }

  return <form onSubmit={submit} className="space-y-4">
    <fieldset disabled={save.isPending} className="space-y-4">
      <div><Label htmlFor="map-name">Map name</Label><Input id="map-name" name="name" maxLength={120} required /></div>
      <div><Label htmlFor="map-pui">Permanent map identifier</Label><Input id="map-pui" name="identifier" maxLength={256} required /></div>
      <fieldset className="grid gap-3 rounded-md border p-3 sm:grid-cols-2">
        <legend className="px-1 text-sm font-medium">Source report (optional)</legend>
        <div>
          <Label htmlFor="map-source-uri">Source report URL</Label>
          <Input id="map-source-uri" name="source-uri" type="url" maxLength={2048} />
        </div>
        <div>
          <Label htmlFor="map-source-sha256">Source report SHA-256</Label>
          <Input id="map-source-sha256" name="source-sha256" pattern="[0-9a-f]{64}" maxLength={64} />
        </div>
        <p className="text-sm text-muted-foreground sm:col-span-2">Enter both the HTTPS link and its lowercase SHA-256 checksum.</p>
      </fieldset>
      <div className="grid gap-3 sm:grid-cols-2">
        <div><Label htmlFor="map-crop">Crop</Label><Input id="map-crop" name="crop" maxLength={120} required /></div>
        <div>
          <Label htmlFor="map-kind">Map type</Label>
          <select id="map-kind" className={selectClass} value={kind} onChange={event => setKind(event.target.value as MapKind)}>
            <option value="Physical">Physical · base pairs</option>
            <option value="Genetic">Genetic · centimorgans</option>
          </select>
        </div>
      </div>
      <div>
        <Label htmlFor="map-assembly">Reference assembly</Label>
        <select id="map-assembly" className={selectClass} required={kind === 'Physical'} value={assembly} onChange={event => {
          setAssembly(event.target.value)
          setGroups(current => current.map(group => ({ ...group, reference: '' })))
        }}>
          <option value="">{kind === 'Physical' ? 'Choose a versioned assembly' : 'Standalone genetic map'}</option>
          {available.map(set => <option key={set.referenceSetDbId} value={set.referenceSetDbId}>{set.referenceSetName} · {set.assemblyPUI}</option>)}
        </select>
        {assemblies.isError && <p role="alert" className="text-sm text-destructive">{assemblies.error.message}</p>}
        {sequences.isError && <p role="alert" className="text-sm text-destructive">{sequences.error.message}</p>}
      </div>
      {groups.map((group, index) => <fieldset key={group.id} className="grid gap-3 rounded-md border p-3 sm:grid-cols-2">
        <legend className="px-1 text-sm font-medium">{group.name.trim() || 'Linkage group'}</legend>
        <div>
          <Label htmlFor={`group-name-${group.id}`}>{groups.length === 1 ? 'Linkage group name' : `Linkage group ${index + 1} name`}</Label>
          <Input id={`group-name-${group.id}`} maxLength={120} value={group.name} onChange={event => changeGroup(group.id, { name: event.target.value })} required />
        </div>
        {kind === 'Physical' ? <div>
          <Label htmlFor={`group-ref-${group.id}`}>Reference sequence</Label>
          <select id={`group-ref-${group.id}`} className={selectClass} value={group.reference}
            onChange={event => changeGroup(group.id, { reference: event.target.value })} required>
            <option value="">Choose a sequence</option>
            {sequences.data?.result.data.filter(sequence => (sequence.length ?? 0) > 0).map(sequence =>
              <option key={sequence.referenceDbId} value={sequence.referenceDbId}>{sequence.referenceName} · {sequence.length} bp</option>,
            )}
          </select>
        </div> : <div>
          <Label htmlFor={`group-limit-${group.id}`}>Coordinate limit (cM)</Label>
          <Input id={`group-limit-${group.id}`} type="number" min="0" step="any" value={group.limit}
            onChange={event => changeGroup(group.id, { limit: event.target.value })} required />
        </div>}
        {groups.length > 1 && <Button type="button" variant="ghost" size="sm" onClick={() => setGroups(current => current.filter(row => row.id !== group.id))}>Remove group</Button>}
      </fieldset>)}
      <Button type="button" variant="outline" size="sm" disabled={groups.length >= 100} onClick={() => setGroups(current => [...current, emptyGroup()])}>Add linkage group</Button>
    </fieldset>
    {save.isError && <p role="alert" className="text-sm text-destructive">{save.error.message}</p>}
    <DialogFooter>
      <Button type="button" variant="outline" disabled={save.isPending} onClick={close}>Cancel</Button>
      <Button type="submit" disabled={save.isPending}>{save.isPending ? 'Creating…' : 'Create Map'}</Button>
    </DialogFooter>
  </form>
}

function MapCard({ map }: { map: CatalogMap }) {
  const [open, setOpen] = useState(false)
  const groupQuery = useQuery({
    queryKey: ['brapi-linkage-groups', map.mapDbId],
    queryFn: () => apiClient.genomicMapService.getMapLinkageGroups(map.mapDbId, { pageSize: 100 }),
    enabled: open,
  })
  const info = map.additionalInfo
  return <Card role="region" aria-label={map.mapName}>
    <CardHeader>
      <CardTitle>{map.mapName}</CardTitle>
      <CardDescription>{map.commonCropName} · {map.type} ({map.unit}) · {mapScopes[info.accessScope]}</CardDescription>
    </CardHeader>
    <CardContent className="space-y-3">
      <dl className="grid gap-x-3 gap-y-1 text-sm sm:grid-cols-[max-content_1fr]">
        <dt className="text-muted-foreground">Map identifier</dt><dd className="break-all">{map.mapPUI}</dd>
        <dt className="text-muted-foreground">Assembly</dt><dd className="break-all">{info.referenceSetName ?? 'Standalone genetic map'}{info.assemblyPUI && <div>{info.assemblyPUI}</div>}</dd>
        <dt className="text-muted-foreground">Coordinate origin</dt><dd>{info.coordinateOrigin} {map.unit}</dd>
        <dt className="text-muted-foreground">Linkage groups</dt><dd>{map.linkageGroupCount}</dd>
        {info.sourceReportURI?.startsWith('https://') && info.sourceReportSHA256 && <>
          <dt className="text-muted-foreground">Source report</dt>
          <dd><a className="underline underline-offset-2" href={info.sourceReportURI} target="_blank" rel="noreferrer">Open map report</a></dd>
          <dt className="text-muted-foreground">SHA-256</dt>
          <dd className="break-all font-mono">{info.sourceReportSHA256}</dd>
        </>}
      </dl>
      <div className="flex flex-wrap gap-2">
        <Button variant="outline" size="sm" aria-expanded={open} onClick={() => setOpen(value => !value)}>{open ? 'Hide linkage groups' : 'View linkage groups'}</Button>
        <Button asChild variant="outline" size="sm"><Link to={`/markerpositions?map=${map.mapDbId}`}>View Markers</Link></Button>
      </div>
      {open && groupQuery.isPending && <p role="status" className="text-sm">Loading linkage groups…</p>}
      {open && groupQuery.isError && <p role="alert" className="text-sm text-destructive">{groupQuery.error.message}</p>}
      {open && groupQuery.data && <ul aria-label="Linkage groups" className="divide-y text-sm">
        {groupQuery.data.result.data.map(group => <li key={group.linkageGroupName} className="py-2">
          {group.linkageGroupName} · limit {group.additionalInfo.coordinateLimit} {group.additionalInfo.unit}
        </li>)}
      </ul>}
    </CardContent>
  </Card>
}

export function GenomeMaps() {
  const [open, setOpen] = useState(false)
  const [crop, setCrop] = useState('')
  const [kind, setKind] = useState('')
  const maps = useQuery({
    queryKey: ['brapi-maps', crop, kind],
    queryFn: () => apiClient.genomicMapService.getMaps({ commonCropName: crop.trim() || undefined, type: kind || undefined, pageSize: 1000 }),
  })
  const legacy = useQuery({
    queryKey: ['native-legacy-genome-maps'],
    queryFn: () => apiClient.genomicMapService.getLegacyMaps(),
  })

  return <div className="space-y-5">
    <div className="flex flex-wrap items-center justify-between gap-3">
      <h1 className="text-2xl font-bold">Genome Maps</h1>
      <Dialog open={open} onOpenChange={setOpen}>
        <DialogTrigger asChild><Button>New Map</Button></DialogTrigger>
        <DialogContent className="max-h-[90vh] overflow-y-auto">
          <DialogHeader><DialogTitle>Create Genome Map</DialogTitle>
            <DialogDescription>Register a map with its coordinate system and linkage groups.</DialogDescription>
          </DialogHeader>
          {open && <MapForm close={() => setOpen(false)} />}
        </DialogContent>
      </Dialog>
    </div>
    <div className="grid gap-3 sm:grid-cols-2">
      <div><Label htmlFor="filter-map-crop">Crop name</Label><Input id="filter-map-crop" value={crop} onChange={event => setCrop(event.target.value)} /></div>
      <div><Label htmlFor="filter-map-type">Map type</Label><select id="filter-map-type" className={selectClass} value={kind} onChange={event => setKind(event.target.value)}>
        <option value="">All types</option><option value="Physical">Physical</option><option value="Genetic">Genetic</option>
      </select></div>
    </div>
    {maps.isPending && <p role="status">Loading genome maps…</p>}
    {maps.isError && <div role="alert" className="space-y-2 text-destructive"><p>{maps.error.message}</p>
      <Button variant="outline" onClick={() => void maps.refetch()}>Retry</Button>
    </div>}
    {maps.data?.result.data.length === 0 && <p className="text-muted-foreground">No genome maps with declared coordinates found.</p>}
    <div className="grid gap-4 lg:grid-cols-2">
      {maps.data?.result.data.map(map => <MapCard key={map.mapDbId} map={map} />)}
    </div>
    {!!legacy.data?.length && <Card>
      <CardHeader><CardTitle>Maps with unverified coordinates</CardTitle></CardHeader>
      <CardContent><ul className="space-y-2 text-sm">{legacy.data.map(map =>
        <li key={map.id}>{map.name} <span className="text-muted-foreground">· Coordinate units unavailable</span></li>,
      )}</ul></CardContent>
    </Card>}
  </div>
}
