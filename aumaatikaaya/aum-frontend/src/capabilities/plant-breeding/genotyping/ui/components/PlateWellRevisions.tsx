import { useId, useRef, useState, type FormEvent } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Button } from '@/components/ui/button'
import { Label } from '@/components/ui/label'
import { Textarea } from '@/components/ui/textarea'
import { useAuthStore } from '@/platform/auth/auth'
import { plateRegistry, plateRegistryKey, type WellAssignment, type WellCorrection, type WellCorrectionInput } from '../../data/plateRegistry'
import { PlateWellSamplePicker, WellAssignmentTime, WellSampleLineage } from './PlateWellSample'

function AssignmentAttribution({ assignment }: { assignment: WellAssignment }) {
  return <p className="text-muted-foreground">
    {assignment.assigned_by.email || assignment.assigned_by.subject}
    {' · '}
    <WellAssignmentTime milliseconds={assignment.assigned_at_ms} />
  </p>
}

function Revision({ correction }: { correction: WellCorrection }) {
  const { assignment } = correction
  return <li className="space-y-2 border-t pt-3">
    <h5 className="font-semibold">Revision {assignment.revision}</h5>
    <AssignmentAttribution assignment={assignment} />
    <p className="whitespace-pre-wrap break-words"><strong>Reason</strong> {correction.reason}</p>
    <div className="grid gap-3 sm:grid-cols-2">
      <div>
        <p className="mb-1 text-muted-foreground">Previously recorded</p>
        <dl><WellSampleLineage sampleId={correction.previous_sample_id} accessionId={correction.previous_accession_id} /></dl>
      </div>
      <div>
        <p className="mb-1 text-muted-foreground">Corrected assignment</p>
        <dl><WellSampleLineage sampleId={assignment.sample_id} accessionId={assignment.accession_id} /></dl>
      </div>
    </div>
  </li>
}

export function PlateWellRevisions({ plateId, assignment }: { plateId: string; assignment: WellAssignment }) {
  const well = assignment.well
  const permissions = useAuthStore(state => state.user?.permissions)
  const [showHistory, setShowHistory] = useState(false)
  const [reviewed, setReviewed] = useState<WellAssignment | null>(null)
  const [sample, setSample] = useState('')
  const [reason, setReason] = useState('')
  const pending = useRef<WellCorrectionInput | null>(null)
  const reasonId = useId()
  const historyId = useId()
  const queryClient = useQueryClient()
  const wellListKey = [...plateRegistryKey, 'wells', plateId]
  const historyKey = [...plateRegistryKey, 'revisions', plateId, well]
  const history = useQuery({
    queryKey: historyKey,
    queryFn: ({ signal }) => plateRegistry.history(plateId, well, signal),
    enabled: showHistory && Boolean(permissions?.includes('genotyping.read')),
  })
  const save = useMutation({
    mutationFn: (input: WellCorrectionInput) => plateRegistry.correct(plateId, well, input),
    onSuccess: saved => {
      pending.current = null
      setReviewed(null)
      setShowHistory(true)
      queryClient.setQueryData<WellAssignment[]>(wellListKey, current =>
        current?.map(item => item.well === well && item.revision < saved.assignment.revision ? saved.assignment : item))
      void queryClient.invalidateQueries({ queryKey: wellListKey })
      void queryClient.invalidateQueries({ queryKey: historyKey })
    },
    onError: () => {
      void queryClient.invalidateQueries({ queryKey: wellListKey })
      void queryClient.invalidateQueries({ queryKey: historyKey })
    },
  })
  const stale = reviewed !== null && reviewed.revision !== assignment.revision

  function startCorrection() {
    setReviewed(assignment)
    setSample('')
    setReason('')
    save.reset()
  }

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (!reviewed || stale || !sample || !reason.trim() || save.isPending) return
    if (pending.current?.sample_id !== sample || pending.current.reason !== reason.trim()
      || pending.current.expected_revision !== reviewed.revision) {
      pending.current = {
        sample_id: sample,
        reason: reason.trim(),
        expected_revision: reviewed.revision,
        request_id: crypto.randomUUID(),
      }
    }
    save.mutate(pending.current)
  }

  return <div className="space-y-3">
    <div className="flex flex-wrap gap-2">
      {permissions?.includes('genotyping.write') && !reviewed &&
        <Button variant="outline" onClick={startCorrection}>Correct Assignment</Button>}
      {permissions?.includes('genotyping.read') &&
        <Button variant="outline" aria-controls={historyId} aria-expanded={showHistory}
          onClick={() => setShowHistory(show => !show)}>{showHistory ? 'Hide History' : 'View History'}</Button>}
    </div>
    {reviewed && <form className="space-y-3 rounded-md border p-3" onSubmit={submit}>
      <PlateWellSamplePicker label="Replacement Sample" value={sample} onChange={setSample}
        exclude={reviewed.sample_id} disabled={save.isPending || stale} />
      <div className="space-y-2">
        <Label htmlFor={reasonId}>Correction Reason</Label>
        <Textarea id={reasonId} required maxLength={500} rows={2} value={reason}
          disabled={save.isPending || stale} onChange={event => setReason(event.target.value)} />
      </div>
      {stale && <p role="alert">The well assignment changed. Review the current sample before starting a new correction.</p>}
      {save.isError && !stale && <p role="alert" className="text-destructive">{save.error.message}</p>}
      <div className="flex gap-2">
        <Button type="submit" disabled={!sample || !reason.trim() || save.isPending || stale}>
          {save.isPending ? 'Saving…' : 'Save Correction'}
        </Button>
        <Button type="button" variant="outline" disabled={save.isPending} onClick={() => setReviewed(null)}>Cancel</Button>
      </div>
    </form>}
    {save.isSuccess && <p role="status">Revision {save.data.assignment.revision} saved.</p>}
    {showHistory && permissions?.includes('genotyping.read') &&
      <section id={historyId} aria-label="Assignment History" className="space-y-2 rounded-md border p-3 text-sm">
        <h4 className="font-semibold">Assignment History</h4>
        {history.isPending && <p role="status">Loading assignment history…</p>}
        {history.isError && <p role="alert">Unable to load assignment history.{' '}
          <Button variant="outline" onClick={() => void history.refetch()}>Retry</Button>
        </p>}
        {history.data && <ol className="space-y-3">
          {[...history.data.corrections].reverse().map(correction =>
            <Revision key={correction.assignment.revision} correction={correction} />)}
          <li className="space-y-2">
            <h5 className="font-semibold">Original assignment</h5>
            <AssignmentAttribution assignment={history.data.original} />
            <dl className="grid gap-2 sm:grid-cols-2">
              <WellSampleLineage sampleId={history.data.original.sample_id} accessionId={history.data.original.accession_id} />
            </dl>
          </li>
        </ol>}
      </section>}
  </div>
}
