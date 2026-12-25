import { useRef, useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { useAuthStore } from '@/platform/auth/auth'
import { ApiError } from '@/shared/lib/api-errors'
import { fileChecksum, type ReturnIdentity, labHandoffKey, manifestPageSize, plateManifests, type FrozenManifest, type ManifestRow } from '../../data/plate-manifests'
import { PlateLabHandoff } from './PlateLabHandoff'

function ManifestTable({ rows, label }: { rows: ManifestRow[]; label: string }) {
  return <div className="overflow-x-auto">
    <table className="w-full text-left text-sm" aria-label={label}>
      <thead className="border-b">
        <tr><th className="p-2">Well</th><th className="p-2">Sample ID</th><th className="p-2">Accession ID</th><th className="p-2">Revision</th></tr>
      </thead>
      <tbody>
        {rows.map(row => <tr key={row.well} className="border-b last:border-0">
          <td className="p-2">{row.well}</td>
          <td className="break-all p-2 font-mono text-xs">{row.sample_id}</td>
          <td className="break-all p-2 font-mono text-xs">{row.accession_id}</td>
          <td className="p-2">{row.revision}</td>
        </tr>)}
      </tbody>
    </table>
  </div>
}

function ManifestReadiness({ rows, sha256 }: { rows: ManifestRow[]; sha256: string }) {
  const sampleCount = new Set(rows.map(row => row.sample_id)).size
  const accessionCount = new Set(rows.map(row => row.accession_id)).size
  return <section aria-label="Manifest readiness" className="space-y-2 rounded-md border p-3 text-sm">
    <h4 className="font-semibold">Manifest readiness</h4>
    <p>{rows.length} of 96 wells assigned</p>
    {rows.length ? <>
      <p>{sampleCount} distinct {sampleCount === 1 ? 'sample' : 'samples'} · {accessionCount} {accessionCount === 1 ? 'accession' : 'accessions'}</p>
      <dl>
        <dt className="text-muted-foreground">Preview SHA-256</dt>
        <dd className="break-all font-mono">{sha256}</dd>
      </dl>
    </> : <p>Assign a sample before freezing a manifest.</p>}
  </section>
}

function OriginalReturn({ checksum }: { checksum: string }) {
  const verify = useMutation({
    mutationFn: async (file: File) => {
      if (file.size > 32 * 1024) throw new Error('Choose a CSV of at most 32 KiB.')
      return await fileChecksum(await file.arrayBuffer()) === checksum
    },
    gcTime: 0,
    retry: false,
  })
  return <div className="space-y-1 rounded-md border p-3 text-sm">
    <Label htmlFor="original-return">Verify original return CSV</Label>
    <p className="text-muted-foreground">Compare exact bytes on this device. The file stays here.</p>
    <Input id="original-return" type="file" accept=".csv,text/csv" disabled={verify.isPending}
      onChange={event => {
        const file = event.currentTarget.files?.[0]
        if (file) verify.mutate(file)
        else verify.reset()
      }} />
    {verify.isError && <p role="alert">{verify.error.message}</p>}
    {verify.isSuccess && <p role="status">{verify.data ? 'File matches the saved return.' : 'File does not match the saved return.'}</p>}
  </div>
}

function ReturnedSamples({ plateId, manifest, canWrite }: {
  plateId: string
  manifest: FrozenManifest
  canWrite: boolean
}) {
  const queryClient = useQueryClient()
  const handoff = useQuery({
    queryKey: labHandoffKey(plateId, manifest.id),
    queryFn: ({ signal }) => plateManifests.labHandoff(plateId, manifest.id, signal),
    retry: false,
  })
  const [labId, setLabId] = useState<string>()
  const [file, setFile] = useState<File>()
  const [page, setPage] = useState(0)
  const [selected, setSelected] = useState<ReturnIdentity>()
  const historyKey = ['plate-return-history', plateId, manifest.id]
  const detailKey = ['plate-return', plateId, manifest.id, manifest.sha256]
  const coverageKey = ['plate-return-coverage', plateId, manifest.id]
  const coverage = useQuery({
    queryKey: [...coverageKey, labId],
    queryFn: ({ signal }) => plateManifests.returnCoverage(plateId, manifest.id, signal, labId),
  })
  const history = useQuery({
    queryKey: [...historyKey, labId, page],
    queryFn: ({ signal }) => plateManifests.returns(plateId, manifest.id, page, signal, labId),
  })
  const detail = useQuery({
    queryKey: [...detailKey, selected],
    queryFn: ({ signal }) => plateManifests.savedReturn(plateId, manifest.id, manifest.sha256, selected!, signal),
    enabled: !!selected,
    retry: false,
  })
  const check = useMutation({
    mutationFn: async (selected: File) => {
      if (selected.size > 32 * 1024) throw new Error('Use a returned sample CSV of at most 32 KiB.')
      const csv = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(await selected.arrayBuffer())
      const report = await plateManifests.reconcile(plateId, manifest.id, manifest.sha256, csv, labId)
      return { csv, report, labId }
    },
    onSuccess: () => setSelected(undefined),
  })
  const save = useMutation({
    mutationFn: (review: { csv: string; labId?: string }) =>
      plateManifests.saveReturn(plateId, manifest.id, manifest.sha256, review.csv, review.labId),
    onSuccess: receipt => {
      check.reset()
      const identity = { source_sha256: receipt.source_sha256, lab_handoff_id: receipt.lab_handoff_id }
      queryClient.setQueryData([...detailKey, identity], receipt)
      setSelected(identity)
      setPage(0)
      void queryClient.invalidateQueries({ queryKey: historyKey })
      void queryClient.invalidateQueries({ queryKey: coverageKey })
    },
  })
  const receipt = detail.isSuccess ? detail.data : undefined
  const result = selected ? receipt?.report : check.data?.report
  const busy = check.isPending || save.isPending
  const error = check.error ?? save.error ?? history.error ?? detail.error ?? coverage.error
  const overview = coverage.data
  return <section aria-label="Returned identities" className="space-y-2 border-t pt-3">
    {handoff.data && <div className="flex flex-wrap items-center gap-2">
      <Label htmlFor="plate-return-format">Return format</Label>
      <select id="plate-return-format" disabled={busy} value={labId ? 'lab-order' : 'identity'}
        className="max-w-full rounded-md border bg-background px-2 py-1 text-sm"
        onChange={event => {
          setLabId(event.target.value === 'lab-order' ? handoff.data?.id : undefined)
          check.reset()
          save.reset()
          setFile(undefined)
          setSelected(undefined)
          setPage(0)
        }}>
        <option value="identity">Identity CSV · all saved returns</option>
        <option value="lab-order">Lab order CSV · this order only</option>
      </select>
    </div>}
    {overview && <div className="space-y-1 text-sm">
      <p role="status">
        {overview.matched_wells.length} of {manifest.snapshot.rows.length} frozen wells matched across {overview.saved_files} saved {overview.saved_files === 1 ? 'file' : 'files'}.
      </p>
      {overview.saved_files > 0 && overview.outstanding_wells.length > 0 &&
        <p>Outstanding wells across saved files {overview.outstanding_wells.join(', ')}</p>}
    </div>}
    <Label htmlFor="plate-returned-samples">Returned sample CSV</Label>
    <p className="text-sm text-muted-foreground">
      {labId ? 'Use well,sample_id,lab_namespace,order_reference,manifest_sha256 in that order. Every row must match the recorded lab order.'
        : 'Use the columns well and sample_id to check the returned identities against this manifest.'}
    </p>
    <div className="flex flex-wrap items-center gap-2">
      <Input key={labId ?? 'identity'} id="plate-returned-samples"  type="file" accept=".csv,text/csv" className="w-auto max-w-full"
        disabled={busy} onChange={event => {
          setFile(event.target.files?.[0])
          check.reset()
          save.reset()
          setSelected(undefined)
        }} />
      <Button type="button" variant="outline" disabled={!file || busy}
        onClick={() => {
          if (!file) return
          save.reset()
          check.mutate(file)
        }}>Check Returned Samples</Button>
    </div>
    {!!history.data?.length && <ul aria-label="Saved reconciliations" className="space-y-1">
      {history.data.map(record => <li key={record.source_sha256}>
        <Button type="button" variant="outline" size="sm" disabled={busy}
          onClick={() => {
            save.reset()
            check.reset()
            setSelected({ source_sha256: record.source_sha256, lab_handoff_id: labId ?? record.lab_handoff_id })
          }}>
          Open Saved Return {record.lab_handoff_id ? '· lab order ' : ''}· {new Date(record.recorded_at_ms).toLocaleString()} · {record.matched} matched
        </Button>
      </li>)}
    </ul>}
    {(page > 0 || history.data?.length === manifestPageSize) && <div className="flex flex-wrap gap-2">
      <Button type="button" variant="outline" size="sm" disabled={page === 0} onClick={() => setPage(page - 1)}>Newer returns</Button>
      <Button type="button" variant="outline" size="sm" disabled={history.data?.length !== manifestPageSize}
        onClick={() => setPage(page + 1)}>Older returns</Button>
    </div>}
    {check.isPending && <p role="status" className="text-sm">Checking returned identities…</p>}
    {selected && detail.isPending && <p role="status" className="text-sm">Loading saved return…</p>}
    {error && <p role="alert" className="text-sm text-destructive">{error.message}</p>}
    {receipt && <dl className="grid gap-x-3 gap-y-1 text-sm sm:grid-cols-[max-content_1fr]">
      {receipt.lab_handoff_id && <>
        <dt className="text-muted-foreground">Lab order reference</dt>
        <dd className="break-all">{receipt.lab_handoff_id === handoff.data?.id
          ? handoff.data.order_reference : receipt.lab_handoff_id}</dd>
      </>}
      <dt className="text-muted-foreground">Returned file SHA-256</dt>
      <dd className="break-all font-mono">{receipt.source_sha256}</dd>
      <dt className="text-muted-foreground">Reviewed by</dt><dd>{receipt.actor.email || receipt.actor.subject}</dd>
      <dt className="text-muted-foreground">Saved at</dt><dd>{new Date(receipt.recorded_at_ms).toLocaleString()}</dd>
    </dl>}
    {receipt && <OriginalReturn key={receipt.source_sha256} checksum={receipt.source_sha256} />}
    {result && <>
      <p role="status" className="text-sm">{result.matched} matched · {result.unresolved_wells.length} unresolved wells</p>
      {result.plate_changed && <p className="text-sm font-semibold">
        {receipt ? 'The plate differed from this manifest when the return was saved.' : 'The current plate differs from this manifest.'}
      </p>}
      {result.unresolved_wells.length > 0 && <p className="text-sm">Unresolved wells {result.unresolved_wells.join(', ')}</p>}
      <div className="overflow-x-auto">
        <table aria-label="Returned Sample Check" className="w-full text-left text-sm">
          <thead className="border-b"><tr><th className="p-2">Well</th><th className="p-2">Returned sample</th><th className="p-2">Match</th></tr></thead>
          <tbody>
            {result.rows.map(row => <tr key={row.line} className="border-b last:border-0">
              <td className="p-2">{row.well}</td>
              <td className="break-all p-2 font-mono text-xs">{row.sample_id ?? '—'}</td>
              <td className="p-2">{row.errors.join('. ') || row.accession_id}</td>
            </tr>)}
          </tbody>
        </table>
      </div>
      {canWrite && !selected && check.data && result.rows.every(row => row.errors.length === 0) &&
        <Button type="button" disabled={busy} onClick={() => {
          if (check.data) save.mutate(check.data)
        }}>{save.isPending ? 'Saving Reconciliation…' : 'Save Reconciliation'}</Button>}
    </>}
  </section>
}

function ManifestPanel({ plateId, canWrite, canRecordHandoff }: {
  plateId: string; canWrite: boolean; canRecordHandoff: boolean
}) {
  const queryClient = useQueryClient()
  const [page, setPage] = useState(0)
  const [selected, setSelected] = useState('')
  const [lastExport, setLastExport] = useState<{ manifestId: string; receiptId: string }>()
  const pending = useRef<{ id: string; sha256: string } | null>(null)
  const historyKey = ['plate-manifest-history', plateId]
  const detailKey = ['plate-manifest', plateId]
  const history = useQuery({
    queryKey: [...historyKey, page],
    queryFn: ({ signal }) => plateManifests.list(plateId, page, signal),
  })
  const detail = useQuery({
    queryKey: [...detailKey, selected],
    queryFn: ({ signal }) => plateManifests.detail(plateId, selected, signal),
    enabled: !!selected,
  })
  const preview = useMutation({ mutationFn: () => plateManifests.preview(plateId) })
  const freeze = useMutation({
    mutationFn: ({ id, sha256 }: { id: string; sha256: string }) => plateManifests.freeze(plateId, id, sha256),
    onError: error => {
      if (error instanceof ApiError && error.statusCode === 409) {
        pending.current = null
        preview.reset()
      }
    },
    onSuccess: manifest => {
      pending.current = null
      preview.reset()
      queryClient.setQueryData([...detailKey, manifest.id], manifest)
      setPage(0)
      setSelected(manifest.id)
      void queryClient.invalidateQueries({ queryKey: historyKey })
    },
  })
  const download = useMutation({
    mutationFn: async (manifest: FrozenManifest) => {
      const { blob, receiptId } = await plateManifests.download(plateId, manifest.id, manifest.sha256)
      const { downloadBlob } = await import('@/shared/lib/spreadsheet')
      setLastExport({ manifestId: manifest.id, receiptId })
      downloadBlob(blob, `plate-manifest-${manifest.id}.json`)
    },
  })
  const reviewed = preview.data
  const saved = detail.data
  const failure = preview.error ?? freeze.error ?? history.error ?? detail.error ?? download.error
  const refresh = () => {
    setSelected('')
    freeze.reset()
    download.reset()
    preview.mutate()
  }
  const open = (id: string) => {
    preview.reset()
    freeze.reset()
    download.reset()
    setSelected(id)
  }
  const save = () => {
    if (!reviewed?.snapshot.rows.length || freeze.isPending) return
    if (pending.current?.sha256 !== reviewed.sha256) pending.current = { id: crypto.randomUUID(), sha256: reviewed.sha256 }
    freeze.mutate(pending.current)
  }
  return <section className="space-y-3 rounded-md border p-3" aria-label="Submission Manifests">
    <div className="flex flex-wrap items-center justify-between gap-2">
      <h3 className="font-semibold">Submission Manifests</h3>
      {canWrite && <Button type="button" size="sm" variant="outline" disabled={freeze.isPending || preview.isPending}
        onClick={refresh}>Review Current Plate</Button>}
    </div>
    {history.isPending && <p role="status" className="text-sm">Loading saved manifests…</p>}
    {history.data?.length === 0 && <p className="text-sm text-muted-foreground">No manifests saved for this plate.</p>}
    {!!history.data?.length && <ul className="space-y-1">
      {history.data.map(record => <li key={record.id}>
        <Button type="button" variant="outline" size="sm" disabled={freeze.isPending || preview.isPending}
          onClick={() => open(record.id)}>
          Open Manifest · {new Date(record.recorded_at_ms).toLocaleString()} · {record.well_count} wells
        </Button>
      </li>)}
    </ul>}
    {(page > 0 || history.data?.length === manifestPageSize) && <div className="flex flex-wrap gap-2">
      <Button type="button" size="sm" variant="outline" disabled={page === 0} onClick={() => setPage(page - 1)}>Newer manifests</Button>
      <Button type="button" size="sm" variant="outline" disabled={history.data?.length !== manifestPageSize}
        onClick={() => setPage(page + 1)}>Older manifests</Button>
    </div>}
    {failure && <p role="alert" className="text-sm text-destructive">{failure.message}</p>}
    {(preview.isPending || (selected && detail.isPending)) && <p role="status" className="text-sm">Loading manifest…</p>}
    {reviewed && <>
      <ManifestReadiness rows={reviewed.snapshot.rows} sha256={reviewed.sha256} />
      {reviewed.snapshot.rows.length > 0 &&
        <ManifestTable rows={reviewed.snapshot.rows} label="Current Manifest Preview" />}
      <Button type="button" disabled={freeze.isPending || !reviewed.snapshot.rows.length} onClick={save}>
        {freeze.isPending ? 'Freezing Manifest…' : 'Freeze Manifest'}
      </Button>
    </>}
    {saved && <div className="space-y-3">
      <dl className="grid gap-x-3 gap-y-1 text-sm sm:grid-cols-[max-content_1fr]">
        <dt className="text-muted-foreground">Manifest ID</dt><dd className="break-all">{saved.id}</dd>
        <dt className="text-muted-foreground">SHA-256</dt><dd className="break-all font-mono">{saved.sha256}</dd>
        <dt className="text-muted-foreground">Frozen by</dt><dd>{saved.actor.email || saved.actor.subject}</dd>
        <dt className="text-muted-foreground">Frozen at</dt><dd>{new Date(saved.recorded_at_ms).toLocaleString()}</dd>
      </dl>
      <Button type="button" variant="outline" disabled={download.isPending}
        onClick={() => download.mutate(saved)}>
        {download.isPending ? 'Preparing Manifest…' : 'Download Manifest JSON'}
      </Button>
      <ManifestTable rows={saved.snapshot.rows} label="Frozen Manifest" />
      {lastExport?.manifestId === saved.id &&
        <p className="break-all text-sm">Manifest export receipt {lastExport.receiptId}</p>}
      <PlateLabHandoff key={`lab-handoff-${saved.id}`} plateId={plateId} manifest={saved}
        canRecord={canRecordHandoff} latestExport={lastExport?.manifestId === saved.id ? lastExport.receiptId : undefined} />
      <ReturnedSamples key={`returned-samples-${saved.id}`} plateId={plateId} manifest={saved} canWrite={canWrite} />
    </div>}
  </section>
}

export function PlateSubmissionManifests({ plateId }: { plateId: string }) {
  const [open, setOpen] = useState(false)
  const permissions = useAuthStore(state => state.user?.permissions)
  if (!permissions?.includes('genotyping.read')) return null
  return <>
    <div>
      <Button type="button" variant="outline" aria-expanded={open} onClick={() => setOpen(!open)}>Submission Manifests</Button>
    </div>
    {open && <ManifestPanel plateId={plateId} canWrite={permissions.includes('genotyping.write')}
      canRecordHandoff={permissions.includes('genotyping.lab_handoff.record')} />}
  </>
}
