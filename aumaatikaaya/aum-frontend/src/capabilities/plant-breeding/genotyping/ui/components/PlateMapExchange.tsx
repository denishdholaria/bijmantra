import { useRef, useState } from 'react'
import { useMutation, useQueryClient } from '@tanstack/react-query'
import { Button } from '@/components/ui/button'
import { useAuthStore } from '@/platform/auth/auth'
import { plateRegistry, plateRegistryKey } from '../../data/plateRegistry'

export function PlateMapExchange({ plateId }: { plateId: string }) {
  const permissions = useAuthStore(state => state.user?.permissions)
  const canRead = permissions?.includes('genotyping.read')
  const canWrite = permissions?.includes('genotyping.write')
  const [open, setOpen] = useState(false)
  const [file, setFile] = useState<File | null>(null)
  const [saved, setSaved] = useState<number | null>(null)
  const request = useRef<{ csv: string; id: string } | null>(null)
  const query = useQueryClient()

  const preview = useMutation({
    mutationFn: async (selected: File) => {
      if (selected.size > 32 * 1024) throw new Error('Use a plate map under 32 KiB.')
      const csv = await selected.text()
      return { csv, result: await plateRegistry.previewMap(plateId, csv) }
    },
  })
  const apply = useMutation({
    mutationFn: ({ csv, id }: { csv: string; id: string }) => plateRegistry.importMap(plateId, csv, id),
    onSuccess: ({ placed }) => {
      setSaved(placed)
      setFile(null)
      preview.reset()
      request.current = null
      void query.invalidateQueries({ queryKey: [...plateRegistryKey, 'wells', plateId] })
    },
  })
  const exportCsv = useMutation({
    mutationFn: async () => {
      const csv = await plateRegistry.exportMap(plateId)
      const { downloadBlob } = await import('@/shared/lib/spreadsheet')
      downloadBlob(csv, 'plate-map.csv')
    },
  })

  function chooseFile(next: File | null) {
    setFile(next)
    setSaved(null)
    preview.reset()
    apply.reset()
    request.current = null
  }

  function confirm() {
    if (!preview.data?.result.ready || preview.isPending || apply.isPending) return
    const csv = preview.data.csv
    if (request.current?.csv !== csv) request.current = { csv, id: crypto.randomUUID() }
    apply.mutate(request.current)
  }

  const failure = preview.error ?? apply.error ?? exportCsv.error
  const busy = preview.isPending || apply.isPending

  if (!canRead && !canWrite) return null

  return <section aria-label="Plate map exchange" className="space-y-3">
    <div className="flex flex-wrap gap-2">
      {canWrite && <Button type="button" variant="outline" aria-expanded={open}
        disabled={busy} onClick={() => setOpen(!open)}>Import Plate Map</Button>}
      {canRead && <Button type="button" variant="outline" disabled={exportCsv.isPending}
        onClick={() => exportCsv.mutate()}>{exportCsv.isPending ? 'Preparing CSV…' : 'Export Plate Map CSV'}</Button>}
    </div>
    {open && canWrite && <div className="space-y-3 rounded-md border p-3">
      <p className="text-sm text-muted-foreground">Use the UUID from the sample’s detail page URL.</p>
      <label className="grid gap-1 text-sm font-medium">
        Plate Map CSV
        <input key={saved ?? 'draft'} type="file" accept=".csv,text/csv" disabled={busy}
          onChange={event => chooseFile(event.currentTarget.files?.[0] ?? null)} />
      </label>
      <Button type="button" variant="link" className="px-0"
        onClick={async () => {
          const { downloadBlob } = await import('@/shared/lib/spreadsheet')
          downloadBlob(new Blob(['well,sample_id\r\n'], { type: 'text/csv' }), 'plate-map-template.csv')
        }}>
        Download plate map template
      </Button>
      <div>
        <Button type="button" variant="outline" disabled={!file || busy} onClick={() => {
          if (!file) return
          apply.reset()
          preview.mutate(file)
        }}>{preview.isPending ? 'Previewing…' : 'Preview Plate Map'}</Button>
      </div>
      {preview.data && <>
        <div className="max-h-64 overflow-auto rounded-md border">
          <table className="w-full text-left text-sm">
            <caption className="sr-only">Plate Map Preview</caption>
            <thead><tr>{['CSV Row', 'Well', 'Sample', 'Validation'].map(column =>
              <th key={column} scope="col" className="p-2">{column}</th>)}</tr></thead>
            <tbody>{preview.data.result.rows.map(row => <tr key={row.line} className="border-t align-top">
              <td className="p-2">{row.line}</td>
              <td className="p-2">{row.well}</td>
              <td className="p-2">{row.sample_name ?? row.sample_id ?? '—'}</td>
              <td className="p-2">{row.errors.length ? row.errors.join('. ') : 'Ready'}</td>
            </tr>)}</tbody>
          </table>
        </div>
        <Button type="button" disabled={!preview.data.result.ready || busy} onClick={confirm}>
          {apply.isPending ? 'Importing…' : `Import ${preview.data.result.rows.length} Wells`}
        </Button>
      </>}
      {saved !== null && <p role="status">Imported {saved} {saved === 1 ? 'well' : 'wells'}.</p>}
    </div>}
    {failure && <p role="alert" className="text-destructive">{failure.message}</p>}
  </section>
}
