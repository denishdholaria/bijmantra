import { useAccessionRead } from '../../hooks/useAccessionRead'
import { useEffect, useRef, useState } from 'react'
import { Button } from '@/shared/ui/button'
import { comparePassportBatch } from '../../data/passportComparison'

type Review = Awaited<ReturnType<typeof comparePassportBatch>>
type State =
  | { status: 'idle' | 'failed' | 'cancelled' }
  | { status: 'running'; done: number }
  | { status: 'complete'; rows: Review; finishedAt: string }

export function PassportBatchComparison({ batchId, total }: { batchId: string; total: number }) {
  const read = useAccessionRead()
  const active = useRef<AbortController | null>(null)
  const [state, setState] = useState<State>({ status: 'idle' })
  useEffect(() => () => active.current?.abort(), [])

  async function start() {
    const controller = new AbortController()
    active.current = controller
    const { signal } = controller
    setState({ status: 'running', done: 0 })
    try {
      const rows = await read(comparePassportBatch(batchId, total, signal, done => {
        if (!signal.aborted) setState({ status: 'running', done })
      }))
      if (!signal.aborted) setState({ status: 'complete', rows, finishedAt: new Date().toISOString() })
    } catch {
      if (!signal.aborted) setState({ status: 'failed' })
    } finally {
      if (active.current === controller) active.current = null
    }
  }

  return <section aria-labelledby="batch-review" className="space-y-2 border-t pt-3">
    <h2 id="batch-review" className="font-semibold">Whole batch comparison</h2>
    <p>Check all {total} accessions across every page. Completed Seed Bank reads leave receipts, even if you stop.</p>
    {state.status === 'running' ? <>
      <p role="status">Checked {state.done} of {total} accessions…</p>
      <Button variant="outline" type="button" onClick={() => {
        active.current?.abort()
        setState({ status: 'cancelled' })
      }}>Cancel comparison</Button>
    </> : <Button variant="outline" type="button" onClick={start}>Compare whole batch with BrAPI</Button>}
    {state.status === 'cancelled' && <p role="status">Comparison cancelled. No report was created.</p>}
    {state.status === 'failed' && <p role="alert" className="text-destructive">
      Could not verify the whole batch. Reload the catalogue and check your access before retrying.
    </p>}
    {state.status === 'complete' && <BatchReport batchId={batchId} rows={state.rows} finishedAt={state.finishedAt} />}
  </section>
}

function BatchReport({ batchId, rows, finishedAt }: { batchId: string; rows: Review; finishedAt: string }) {
  const differences = rows.filter(row => row.differences.length)
  const omissions = rows.filter(row => row.omissions.length)
  const [failed, setFailed] = useState(false)
  async function download() {
    try {
      const { downloadBlob } = await import('@/shared/lib/spreadsheet')
      const json = JSON.stringify({ batchId, finishedAt, records: rows.length, rows }, null, 2)
      downloadBlob(new Blob([json], { type: 'application/json' }), 'passport-comparison.json')
      setFailed(false)
    } catch {
      setFailed(true)
    }
  }
  return <>
    <p role="status" className="font-medium">Checked {rows.length} accessions · {rows[0].profile} profile · {differences.length} with differences · {omissions.length} with omissions</p>
    {differences.length > 0 && <ul aria-label="Batch differences" className="max-h-52 overflow-auto break-words">
      {differences.map(row => <li key={row.id}>{row.number} · Differs in {row.differences.join(', ')}</li>)}
    </ul>}
    {omissions.length > 0 && <p>Check your sharing policy for omitted fields including {Array.from(new Set(omissions.flatMap(row => row.omissions))).join(', ')}.</p>}
    <p className="text-muted-foreground">The report includes accession numbers, identifiers, read receipts and field names. Keep it within your organization.</p>
    <Button variant="outline" type="button" onClick={download}>Download comparison JSON</Button>
    {failed && <p role="alert">Could not download the comparison. Try again.</p>}
  </>
}
