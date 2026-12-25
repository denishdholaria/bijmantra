import { useRef, useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Link } from 'react-router-dom'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle, DialogTrigger } from '@/components/ui/dialog'
import type { Plate } from '@/types/generated/Plate'
import { plateRegistry, plateRegistryKey, type WellAssignment } from '../../data/plateRegistry'
import { PlateMapExchange } from './PlateMapExchange'
import { PlateSubmissionManifests } from './PlateSubmissionManifests'
import { PlateWellRevisions } from './PlateWellRevisions'
import { PlateWellSamplePicker, WellAssignmentTime, WellSampleLineage } from './PlateWellSample'

const rows = 'ABCDEFGH'.split('')
const columns = Array.from({ length: 12 }, (_, index) => index + 1)
function AssignedSample({ assignment }: { assignment: WellAssignment }) {
  return <dl className="grid gap-3 text-sm sm:grid-cols-2">
    <WellSampleLineage sampleId={assignment.sample_id} accessionId={assignment.accession_id} />
    <div><dt className="font-semibold">Assigned By</dt><dd>{assignment.assigned_by.email || assignment.assigned_by.subject}</dd></div>
    <div><dt className="font-semibold">Assigned On</dt><dd>
      <WellAssignmentTime milliseconds={assignment.assigned_at_ms} />
    </dd></div>
  </dl>
}

export function PlateWells({ plate }: { plate: Plate }) {
  const [open, setOpen] = useState(false)
  const [selected, setSelected] = useState('')
  const [sample, setSample] = useState('')
  const pending = useRef<{ key: string; id: string } | null>(null)
  const queryClient = useQueryClient()
  const key = [...plateRegistryKey, 'wells', plate.id]
  const wells = useQuery({
    queryKey: key,
    queryFn: ({ signal }) => plateRegistry.wells(plate.id, signal),
    enabled: open,
    staleTime: 0,
    refetchOnWindowFocus: true,
  })
  const occupied = new Map(wells.data?.map(assignment => [assignment.well, assignment]))
  const assignment = occupied.get(selected)
  const save = useMutation({
    mutationFn: ({ well, sampleId, id }: { well: string; sampleId: string; id: string }) =>
      plateRegistry.assign(plate.id, well, sampleId, id),
    onSuccess: saved => {
      pending.current = null
      queryClient.setQueryData<WellAssignment[]>(key, current =>
        current?.some(well => well.well === saved.well) ? current : [...(current ?? []), saved])
      void queryClient.invalidateQueries({ queryKey: key })
    },
    onError: () => void queryClient.invalidateQueries({ queryKey: key }),
  })

  function chooseWell(well: string) {
    setSelected(well)
    setSample('')
    save.reset()
  }

  function submit() {
    if (!selected || !sample || assignment || save.isPending) return
    const draft = `${selected}:${sample}`
    if (pending.current?.key !== draft) pending.current = { key: draft, id: crypto.randomUUID() }
    save.mutate({ well: selected, sampleId: sample, id: pending.current.id })
  }

  return <Dialog open={open} onOpenChange={next => { if (!save.isPending) setOpen(next) }}>
    <DialogTrigger asChild><Button variant="outline">Open Wells</Button></DialogTrigger>
    {open && <DialogContent className="max-h-[90vh] overflow-y-auto sm:max-w-3xl">
      <DialogHeader><DialogTitle>{plate.name} Wells</DialogTitle>
        <DialogDescription>Select a well to see its sample or assign an accession-linked sample.</DialogDescription>
      </DialogHeader>
      {wells.isPending && <p role="status">Loading wells…</p>}
      {wells.isError && <p role="alert">Unable to load wells. <Button variant="outline" onClick={() => void wells.refetch()}>Retry</Button></p>}
      {wells.isSuccess && <PlateMapExchange plateId={plate.id} />}
      {wells.isSuccess && <PlateSubmissionManifests plateId={plate.id} />}
      {wells.isSuccess && <div className="overflow-x-auto pb-1">
        <div className="grid min-w-[29rem] grid-cols-12 gap-1.5" aria-label="96-well plate">
          {rows.flatMap(row => columns.map(column => {
            const well = `${row}${column}`
            const used = occupied.has(well)
            return <Button type="button" key={well} size="sm" variant={used || selected === well ? 'default' : 'outline'}
              aria-label={`Well ${well} ${used ? 'occupied' : 'empty'}`} aria-pressed={selected === well}
              disabled={save.isPending} onClick={() => chooseWell(well)}>{well}</Button>
          }))}
        </div>
      </div>}
      {selected && wells.isSuccess && <section aria-label={`Details for well ${selected}`} className="space-y-3 rounded-md border p-3">
        <h3 className="font-semibold">Well {selected}</h3>
        {assignment ? <>
          <AssignedSample assignment={assignment} />
          <PlateWellRevisions key={selected} plateId={plate.id} assignment={assignment} />
        </> : <>
          <PlateWellSamplePicker key={selected} label="Accession-linked Sample"
            value={sample} onChange={setSample} disabled={save.isPending} />
          <div className="flex flex-wrap items-center gap-3">
            <Button type="button" disabled={!sample || save.isPending} onClick={submit}>
              {save.isPending ? 'Assigning…' : 'Assign Sample'}
            </Button>
            <Link className="text-sm underline" to="/samples/new">Register Sample</Link>
          </div>
        </>}
        {save.isError && <p role="alert" className="text-destructive">{save.error.message}</p>}
        {save.isSuccess && assignment?.revision === 0 && <p role="status">Sample assigned to {save.data.well}.</p>}
      </section>}
    </DialogContent>}
  </Dialog>
}
