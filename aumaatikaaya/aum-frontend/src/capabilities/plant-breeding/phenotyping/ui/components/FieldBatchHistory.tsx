import { useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader } from '@/components/ui/card'
import { fieldMeasurements, type FieldTrait, type Measurement, type Plot } from '../../data/fieldMeasurements'
import { MeasurementHistory } from './MeasurementCorrection'

interface Props {
  studyId: string
  plots: Plot[]
  traits: FieldTrait[]
}

const pageSize = 20

function BatchReadings({ studyId, batchId, plots, traits }: Props & { batchId: string }) {
  const [correction, setCorrection] = useState<string | null>(null)
  const readings = useQuery({
    queryKey: ['field-batch', studyId, batchId],
    queryFn: ({ signal }) => fieldMeasurements.batchReadings(studyId, batchId, signal),
    staleTime: 0,
    refetchOnWindowFocus: true,
  })
  const plotName = (id: string | null) => plots.find(plot => plot.id === id)?.name ?? 'Unavailable plot'
  const describe = (row: Measurement) => `${plotName(row.observation_unit_id)} · ${row.trait_name ?? 'Measurement'} · ${row.value ?? ''} ${row.unit ?? ''}`
  const selected = readings.data?.find(row => row.observation_id === correction)?.current

  if (readings.isPending) return <p role="status">Loading batch readings…</p>
  if (readings.isError) return <div className="space-y-2">
    <p role="alert">Unable to load batch readings.</p>
    <Button type="button" variant="outline" size="sm" onClick={() => void readings.refetch()}>Retry</Button>
  </div>

  return <div className="space-y-3">
    <div className="overflow-auto rounded-md border">
      <table className="w-full text-left text-sm">
        <caption className="sr-only">Batch Readings</caption>
        <thead><tr>
          <th scope="col" className="p-2">Original Reading</th>
          <th scope="col" className="p-2">Current Reading</th>
          <th scope="col" className="p-2">Revisions</th>
        </tr></thead>
        <tbody>{readings.data.map(row => {
          const trait = traits.find(item => item.id === row.submitted.field_trait_id)
          const original = row.original
            ? describe(row.original)
            : `${plotName(row.submitted.observation_unit_id)} · ${trait?.name ?? 'Measurement'} · ${row.submitted.value} ${trait?.unit ?? ''}`
          return <tr key={row.observation_id} className="border-t align-top">
            <td className="p-2">{original}</td>
            <td className="p-2">{row.current ? describe(row.current) : 'Reading unavailable'}</td>
            <td className="p-2">{row.current && row.current.revision > 0
              ? <Button type="button" variant="outline" size="sm" aria-expanded={correction === row.observation_id}
                  aria-label={`View corrections for ${plotName(row.current.observation_unit_id)}, ${row.current.trait_name ?? 'measurement'}`}
                  onClick={() => setCorrection(correction === row.observation_id ? null : row.observation_id)}>
                  Revision {row.current.revision}
                </Button>
              : row.current ? 'Original' : 'Unavailable'}
            </td>
          </tr>
        })}</tbody>
      </table>
    </div>
    {selected && <MeasurementHistory measurement={selected} plots={plots} />}
  </div>
}

export function FieldBatchHistory({ studyId, plots, traits }: Props) {
  const [open, setOpen] = useState(false)
  const [page, setPage] = useState(0)
  const [selected, setSelected] = useState<string | null>(null)
  const batches = useQuery({
    queryKey: ['field-batches', studyId, page],
    queryFn: ({ signal }) => fieldMeasurements.batches(studyId, pageSize + 1, page * pageSize, signal),
    enabled: open,
    staleTime: 0,
    refetchOnWindowFocus: true,
  })

  function changePage(next: number) {
    setSelected(null)
    setPage(next)
  }

  return <Card>
    <CardHeader>
      <Button type="button" variant="outline" className="self-start" aria-expanded={open}
        onClick={() => setOpen(!open)}>Batch History</Button>
    </CardHeader>
    {open && <CardContent className="space-y-3">
      {batches.isPending && <p role="status">Loading batches…</p>}
      {batches.isError && <div className="space-y-2">
        <p role="alert">Unable to load batch history.</p>
        <Button type="button" variant="outline" size="sm" onClick={() => void batches.refetch()}>Retry</Button>
      </div>}
      {batches.data?.length === 0 && <p>No batches have been saved for this study.</p>}
      <ul className="space-y-3">{batches.data?.slice(0, pageSize).map(batch => {
        const recorded = new Date(batch.recorded_at_ms)
        return <li key={batch.id} className="space-y-3 rounded-md border p-3">
          <div className="flex flex-wrap items-center gap-3">
            <span>{batch.actor.email || batch.actor.subject}</span>
            <time dateTime={recorded.toISOString()}>{recorded.toLocaleString()}</time>
            <span>{batch.reading_count} {batch.reading_count === 1 ? 'reading' : 'readings'}</span>
            {batch.source === 'brapi' && <span>BrAPI</span>}
            <Button type="button" variant="outline" size="sm" aria-expanded={selected === batch.id}
              onClick={() => setSelected(selected === batch.id ? null : batch.id)}>
              {selected === batch.id ? 'Hide Batch' : 'View Batch'}
            </Button>
          </div>
          {selected === batch.id && <BatchReadings batchId={batch.id} studyId={studyId} plots={plots} traits={traits} />}
        </li>
      })}</ul>
      {(page > 0 || (batches.data?.length ?? 0) > pageSize) && <nav aria-label="Batch history pages" className="flex items-center gap-2">
        <Button type="button" variant="outline" size="sm" disabled={page === 0} onClick={() => changePage(page - 1)}>Previous</Button>
        <span>Page {page + 1}</span>
        <Button type="button" variant="outline" size="sm" disabled={(batches.data?.length ?? 0) <= pageSize}
          onClick={() => changePage(page + 1)}>Next</Button>
      </nav>}
    </CardContent>}
  </Card>
}
