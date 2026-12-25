import { type FormEvent } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { labHandoffKey, plateManifests, type FrozenManifest } from '../../data/plate-manifests'

export function PlateLabHandoff({ plateId, manifest, canRecord, latestExport }: {
  plateId: string
  manifest: FrozenManifest
  canRecord: boolean
  latestExport?: string
}) {
  const queryClient = useQueryClient()
  const key = labHandoffKey(plateId, manifest.id)
  const handoff = useQuery({
    queryKey: key,
    queryFn: ({ signal }) => plateManifests.labHandoff(plateId, manifest.id, signal),
    retry: false,
  })
  const save = useMutation({
    mutationFn: (data: FormData) => plateManifests.recordLabHandoff(plateId, manifest.id, {
      expected_sha256: manifest.sha256,
      export_receipt_id: String(data.get('export_receipt_id') ?? '').trim(),
      lab_namespace: String(data.get('lab_namespace') ?? '').trim(),
      order_reference: String(data.get('order_reference') ?? '').trim(),
      assay: String(data.get('assay') ?? '').trim(),
    }),
    onSuccess: receipt => queryClient.setQueryData(key, receipt),
  })
  const receipt = handoff.data
  const failure = handoff.error ?? save.error

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (!save.isPending) save.mutate(new FormData(event.currentTarget))
  }

  return <section aria-label="Lab handoff" className="space-y-2 border-t pt-3">
    <h4 className="font-semibold">Lab handoff</h4>
    {handoff.isPending && <p role="status">Loading lab handoff…</p>}
    {failure && <p role="alert" className="text-sm text-destructive">{failure.message}</p>}
    {receipt && <dl className="grid gap-x-3 gap-y-1 text-sm sm:grid-cols-[max-content_1fr]">
      <dt>Lab namespace</dt><dd>{receipt.lab_namespace}</dd>
      <dt>Lab order reference</dt><dd className="break-all">{receipt.order_reference}</dd>
      <dt>Assay</dt><dd>{receipt.assay}</dd>
      <dt>Export receipt ID</dt><dd className="break-all">{receipt.export_receipt_id}</dd>
      <dt>Recorded by</dt><dd>{receipt.actor.email || receipt.actor.subject}</dd>
      <dt>Recorded at</dt><dd>{new Date(receipt.recorded_at_ms).toLocaleString()}</dd>
    </dl>}
    {receipt === null && !canRecord && <p className="text-sm">No lab acknowledgement recorded.</p>}
    {receipt === null && canRecord && <form onSubmit={submit} autoComplete="off" className="space-y-2">
      <p className="text-sm text-muted-foreground">Use the reference issued by the lab for this manifest export.</p>
      <fieldset disabled={save.isPending} className="grid gap-3 sm:grid-cols-2">
        <div><Label htmlFor="handoff-lab">Lab namespace</Label>
          <Input id="handoff-lab" name="lab_namespace" required maxLength={63} /></div>
        <div><Label htmlFor="handoff-order">Lab order reference</Label>
          <Input id="handoff-order" name="order_reference" required maxLength={128} /></div>
        <div><Label htmlFor="handoff-assay">Assay</Label>
          <Input id="handoff-assay" name="assay" required maxLength={120} /></div>
        <div><Label htmlFor="handoff-export">Export receipt ID</Label>
          <Input key={latestExport} id="handoff-export" name="export_receipt_id"
            defaultValue={latestExport} required maxLength={36} /></div>
      </fieldset>
      <Button type="submit" variant="outline" disabled={save.isPending}>
        {save.isPending ? 'Recording…' : 'Record lab acknowledgement'}
      </Button>
    </form>}
  </section>
}
