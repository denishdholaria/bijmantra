import { useId, useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { Link } from 'react-router-dom'
import { accessionCatalogKey, accessionCatalogReader } from '@/capabilities/seed-bank'
import { Button } from '@/components/ui/button'
import { Label } from '@/components/ui/label'
import { sampleRegistry, sampleRegistryKey } from '../../data/sampleRegistry'

const pageSize = 50

interface SamplePickerProps {
  label: string
  value: string
  onChange: (id: string) => void
  disabled: boolean
  exclude?: string
}

export function PlateWellSamplePicker({ label, value, onChange, disabled, exclude }: SamplePickerProps) {
  const id = useId()
  const [page, setPage] = useState(0)
  const samples = useQuery({
    queryKey: [...sampleRegistryKey, 'well-picker', page],
    queryFn: ({ signal }) => sampleRegistry.list(pageSize + 1, page * pageSize, signal),
  })

  function changePage(next: number) {
    onChange('')
    setPage(next)
  }

  return <div className="space-y-2">
    <Label htmlFor={id}>{label}</Label>
    <select id={id} className="h-10 w-full rounded-md border bg-background px-3"
      disabled={disabled} value={value} onChange={event => onChange(event.target.value)}>
      <option value="">Choose a sample</option>
      {samples.data?.slice(0, pageSize).filter(item => item.germplasm_id && item.id !== exclude)
        .map(item => <option key={item.id} value={item.id}>{item.name}</option>)}
    </select>
    {samples.isPending && <p role="status">Loading samples…</p>}
    {samples.isError && <p role="alert">Unable to load samples.</p>}
    {(page > 0 || (samples.data?.length ?? 0) > pageSize) && <div className="flex items-center gap-3">
      <Button type="button" variant="outline" size="sm" disabled={page === 0 || disabled}
        onClick={() => changePage(page - 1)}>Previous</Button>
      <span>Page {page + 1}</span>
      <Button type="button" variant="outline" size="sm" disabled={(samples.data?.length ?? 0) <= pageSize || disabled}
        onClick={() => changePage(page + 1)}>Next</Button>
    </div>}
  </div>
}

export function WellSampleLineage({ sampleId, accessionId }: { sampleId: string; accessionId: string }) {
  const sample = useQuery({
    queryKey: [...sampleRegistryKey, 'detail', sampleId],
    queryFn: ({ signal }) => sampleRegistry.get(sampleId, signal),
  })
  const accession = useQuery({
    queryKey: [...accessionCatalogKey, 'detail', accessionId],
    queryFn: () => accessionCatalogReader.get(accessionId),
  })
  return <>
    <div><dt className="font-semibold">Sample</dt><dd>
      <Link className="underline" to={`/samples/${sampleId}`}>{sample.data?.name ?? 'Open Sample'}</Link>
    </dd></div>
    <div><dt className="font-semibold">Seed Bank Accession</dt><dd>
      <Link className="underline" to={`/seed-bank/accessions/${accessionId}`}>
        {accession.data ? [accession.data.number, accession.data.name].filter(Boolean).join(' — ') : 'Open Accession'}
      </Link>
    </dd></div>
  </>
}

export function WellAssignmentTime({ milliseconds }: { milliseconds: number }) {
  const date = new Date(milliseconds)
  return <time dateTime={date.toISOString()}>{date.toLocaleString()}</time>
}
