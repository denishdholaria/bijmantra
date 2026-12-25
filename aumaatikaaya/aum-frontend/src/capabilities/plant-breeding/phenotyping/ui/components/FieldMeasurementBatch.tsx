import { useRef, useState } from 'react'
import { useMutation, useQueryClient } from '@tanstack/react-query'
import { Button } from '@/components/ui/button'
import { Label } from '@/components/ui/label'
import { Textarea } from '@/components/ui/textarea'
import { fieldMeasurements, type BatchReading, type FieldTrait, type Plot } from '../../data/fieldMeasurements'

interface PreviewRow {
  line: number
  reading: BatchReading
  plot: string
  trait: FieldTrait
}

function prepare(text: string, plots: Plot[], traits: FieldTrait[]) {
  const plotNames = new Map(plots.map(plot => [plot.name.toLowerCase(), plot]))
  const traitNames = new Map(traits.map(trait => [trait.name.toLowerCase(), trait]))
  const rows: PreviewRow[] = []
  const issues: string[] = []
  const cells = new Set<string>()
  let count = 0
  for (const [index, line] of text.replace(/^\uFEFF/, '').split(/\r?\n/).entries()) {
    if (!line.trim()) continue
    const columns = line.split('\t').map(value => value.trim())
    if (!count && columns.map(value => value.toLowerCase()).join('\t') === 'plot\ttrait\tvalue') continue
    count++
    if (count > 100) {
      issues.push('Paste up to 100 readings per batch.')
      break
    }
    const [plotName, traitName, value] = columns
    const plot = plotNames.get(plotName?.toLowerCase())
    const trait = traitNames.get(traitName?.toLowerCase())
    const label = `Line ${index + 1}.`
    if (columns.length !== 3) {
      issues.push(`${label} Provide a plot, trait, and value separated by tabs.`)
    } else if (!plot || !trait) {
      issues.push(`${label} ${!plot ? 'Choose an assigned plot in this study.' : 'Use a trait from your organization’s trait list.'}`)
    } else if (value.length > 64 || !/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?$/i.test(value) || !Number.isFinite(Number(value))) {
      issues.push(`${label} Enter a finite number in ${trait.unit}.`)
    } else {
      const key = `${plot.id}:${trait.id}`
      if (cells.has(key)) issues.push(`${label} This plot and trait already appear in the batch.`)
      else {
        cells.add(key)
        rows.push({ line: index + 1, plot: plot.name, trait, reading: {
          observation_unit_id: plot.id, field_trait_id: trait.id, value,
        } })
      }
    }
  }
  if (!count) issues.push('Paste at least one reading.')
  return { rows, issues }
}

export function FieldMeasurementBatch({ studyId, plots, traits }: { studyId: string; plots: Plot[]; traits: FieldTrait[] }) {
  const queryClient = useQueryClient()
  const [open, setOpen] = useState(false)
  const [text, setText] = useState('')
  const [preview, setPreview] = useState<ReturnType<typeof prepare>>()
  const pending = useRef<{ payload: string; id: string } | null>(null)
  const save = useMutation({
    mutationFn: ({ id, rows }: { id: string; rows: BatchReading[] }) => fieldMeasurements.recordBatch(studyId, id, rows),
    onSuccess: (_, { rows }) => {
      setText('')
      setPreview(undefined)
      pending.current = null
      void queryClient.invalidateQueries({ queryKey: ['field-batches', studyId] })
      for (const plot of new Set(rows.map(row => row.observation_unit_id))) {
        void queryClient.invalidateQueries({ queryKey: ['field-observations', plot] })
      }
    },
  })

  function submit() {
    if (!preview || preview.issues.length || save.isPending) return
    const rows = preview.rows.map(row => row.reading)
    const payload = JSON.stringify(rows)
    if (pending.current?.payload !== payload) pending.current = { payload, id: crypto.randomUUID() }
    save.mutate({ id: pending.current.id, rows })
  }

  return <section className="space-y-3" aria-label="Batch measurement entry">
    <Button type="button" variant="outline" size="sm" aria-expanded={open} onClick={() => setOpen(!open)}>
      {open ? 'Close Batch Entry' : 'Batch Entry'}
    </Button>
    {open && <div className="space-y-3 rounded-md border p-3">
      <div>
        <Label htmlFor="field-measurement-batch">Paste Readings</Label>
        <p id="field-batch-format" className="text-sm text-muted-foreground">
          Copy three spreadsheet columns in this order. Plot, Trait, Value. Use the units in your trait list.
        </p>
        <Textarea id="field-measurement-batch" rows={5} aria-describedby="field-batch-format"
          value={text} disabled={save.isPending} maxLength={60_000} onChange={event => {
            setText(event.target.value)
            setPreview(undefined)
            save.reset()
          }} />
      </div>
      <Button type="button" variant="outline" disabled={save.isPending} onClick={() => setPreview(prepare(text, plots, traits))}>Preview Batch</Button>
      {preview && <>
        {preview.issues.length > 0 && <ul role="alert" className="list-disc pl-5 text-destructive">
          {preview.issues.map(issue => <li key={issue}>{issue}</li>)}
        </ul>}
        {preview.rows.length > 0 && <div className="max-h-72 overflow-auto rounded-md border">
          <table className="w-full text-left text-sm">
            <caption className="sr-only">Batch Preview</caption>
            <thead><tr>{['Line', 'Plot', 'Trait', 'Value', 'Unit'].map(label => <th key={label} scope="col" className="p-2">{label}</th>)}</tr></thead>
            <tbody>{preview.rows.map(row => <tr key={row.line} className="border-t">
              <td className="p-2">{row.line}</td><td className="p-2">{row.plot}</td><td className="p-2">{row.trait.name}</td>
              <td className="p-2">{row.reading.value}</td><td className="p-2">{row.trait.unit}</td>
            </tr>)}</tbody>
          </table>
        </div>}
        <Button type="button" disabled={save.isPending || preview.issues.length > 0} onClick={submit}>
          {save.isPending ? 'Saving Batch…' : `Save ${preview.rows.length} Readings`}
        </Button>
      </>}
      {save.isError && <p role="alert" className="text-destructive">{save.error.message}</p>}
      {save.isSuccess && <p role="status">Saved {save.data.saved} readings.</p>}
    </div>}
  </section>
}
