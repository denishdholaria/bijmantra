import { useRef, useState, type FormEvent } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Textarea } from '@/components/ui/textarea'
import { fieldMeasurements, type FieldTrait, type Measurement, type Plot } from '../../data/fieldMeasurements'

interface Props {
  measurement: Measurement
  plots: Plot[]
  traits: FieldTrait[]
  onSaved: (measurement: Measurement) => void
}

const selectClass = 'h-10 w-full rounded-md border border-input bg-background px-3'

function CorrectionForm({ measurement, plots, traits, onSaved }: Props) {
  const [revision] = useState(measurement.revision)
  const [traitId, setTraitId] = useState(() => measurement.field_trait_id
    ?? traits.find(trait => trait.name === measurement.trait_name && trait.unit === measurement.unit)?.id
    ?? '')
  const pendingRequest = useRef<{ key: string; id: string } | null>(null)
  const save = useMutation({
    mutationFn: (input: Parameters<typeof fieldMeasurements.correct>[1]) => fieldMeasurements.correct(measurement.id, input),
    onSuccess: onSaved,
  })
  const trait = traits.find(item => item.id === traitId)

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (!trait || save.isPending) return
    const fields = new FormData(event.currentTarget)
    const payload = {
      expected_revision: revision,
      observation_unit_id: String(fields.get('plot') ?? ''),
      field_trait_id: trait.id,
      value: String(fields.get('value') ?? '').trim(),
      reason: String(fields.get('reason') ?? '').trim(),
    }
    if (!payload.observation_unit_id || !payload.value || !payload.reason) return
    const key = JSON.stringify(payload)
    if (pendingRequest.current?.key !== key) pendingRequest.current = { key, id: crypto.randomUUID() }
    save.mutate({ ...payload, request_id: pendingRequest.current.id })
  }

  return <form onSubmit={submit} className="mt-3 space-y-3 rounded-md border p-3">
    <div>
      <Label htmlFor={`correct-plot-${measurement.id}`}>Corrected Plot</Label>
      <select id={`correct-plot-${measurement.id}`} name="plot" required
        defaultValue={measurement.observation_unit_id ?? ''} className={selectClass}>
        <option value="">Select a plot</option>
        {plots.map(plot => <option key={plot.id} value={plot.id}>{plot.name}</option>)}
      </select>
    </div>
    <div>
      <Label htmlFor={`correct-trait-${measurement.id}`}>Corrected Trait and Unit</Label>
      <select id={`correct-trait-${measurement.id}`} value={traitId} required
        onChange={event => setTraitId(event.target.value)} className={selectClass}>
        <option value="">Select a trait and unit</option>
        {traits.map(item => <option key={item.id} value={item.id}>{item.name} ({item.unit})</option>)}
      </select>
      {!traits.length && <p className="text-sm text-muted-foreground">Add a trait and unit above to use it in a correction.</p>}
    </div>
    <div>
      <Label htmlFor={`correct-value-${measurement.id}`}>Corrected Value{trait ? ` (${trait.unit})` : ''}</Label>
      <Input id={`correct-value-${measurement.id}`} name="value" type="number" step="any" required defaultValue={measurement.value ?? ''} />
    </div>
    <div>
      <Label htmlFor={`correct-reason-${measurement.id}`}>Reason for Correction</Label>
      <Textarea id={`correct-reason-${measurement.id}`} name="reason" maxLength={1000} required />
    </div>
    {save.isError && <p role="alert" className="text-destructive">{save.error.message}</p>}
    <Button type="submit" disabled={save.isPending || !trait}>Save Correction</Button>
  </form>
}

export function MeasurementHistory({ measurement, plots }: Pick<Props, 'measurement' | 'plots'>) {
  const creation = useQuery({
    queryKey: ['measurement-creation', measurement.id],
    queryFn: ({ signal }) => fieldMeasurements.creation(measurement.id, signal),
  })
  const history = useQuery({
    queryKey: ['measurement-history', measurement.id],
    queryFn: ({ signal }) => fieldMeasurements.history(measurement.id, signal),
    staleTime: 0,
    refetchOnWindowFocus: true,
  })
  const describe = (row: Measurement) => {
    const plot = plots.find(item => item.id === row.observation_unit_id)
    return `${plot?.name ?? row.observation_unit_id ?? 'Unassigned plot'} · ${row.trait_name ?? 'Measurement'} · ${row.value ?? ''} ${row.unit ?? ''}`
  }
  return <section aria-label="Correction history" className="mt-3 space-y-3 rounded-md border p-3">
    <h4 className="font-semibold">Correction History</h4>
    {creation.isError && <p role="alert">Unable to load the original entry attribution.</p>}
    {creation.data && <p className="text-sm">
      Created by {creation.data.actor.email || creation.data.actor.subject} ·{' '}
      <time dateTime={new Date(creation.data.recorded_at_ms).toISOString()}>
        {new Date(creation.data.recorded_at_ms).toLocaleString()}
      </time>
      {creation.data.batch && <> · {creation.data.batch.source === 'brapi' ? 'BrAPI batch' : 'Fieldbook batch'}</>}
    </p>}
    {history.isPending && <p role="status">Loading correction history…</p>}
    {history.isError && <p role="alert">Unable to load correction history.</p>}
    {history.isSuccess && !history.data.length && <p>No corrections yet.</p>}
    <ol className="space-y-3">
      {history.data?.map(entry => <li key={entry.after.revision} className="space-y-1 text-sm">
        <p className="font-medium">Revision {entry.after.revision} · {entry.actor.email || entry.actor.subject} · {new Date(entry.changed_at_ms).toLocaleString()}</p>
        <p><strong>Before</strong> {describe(entry.before)}</p>
        <p><strong>After</strong> {describe(entry.after)}</p>
        <p><strong>Reason</strong> {entry.reason}</p>
      </li>)}
    </ol>
  </section>
}

export function MeasurementCorrection(props: Props & { canCorrect: boolean }) {
  const [panel, setPanel] = useState<'correct' | 'history' | null>(null)
  const queryClient = useQueryClient()
  const { measurement, plots, onSaved, canCorrect } = props

  return <>
    <div className="flex flex-wrap items-center gap-2">
      <span>{measurement.trait_name ?? 'Observation'} · {measurement.value} {measurement.unit}</span>
      {measurement.trait_name && <>
        {canCorrect && <Button type="button" size="sm" variant="outline" aria-expanded={panel === 'correct'}
          onClick={() => setPanel(panel === 'correct' ? null : 'correct')}>
          {panel === 'correct' ? 'Close Correction' : 'Correct'}
        </Button>}
        <Button type="button" size="sm" variant="ghost" aria-expanded={panel === 'history'}
          onClick={() => setPanel(panel === 'history' ? null : 'history')}>History</Button>
      </>}
    </div>
    {canCorrect && panel === 'correct' && <CorrectionForm {...props} onSaved={saved => {
      void queryClient.invalidateQueries({ queryKey: ['measurement-history', measurement.id] })
      setPanel('history')
      onSaved(saved)
    }} />}
    {panel === 'history' && <MeasurementHistory measurement={measurement} plots={plots} />}
  </>
}
