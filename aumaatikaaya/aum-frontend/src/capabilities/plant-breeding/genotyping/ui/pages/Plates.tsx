import { useRef, useState, type FormEvent } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Alert, AlertDescription } from '@/components/ui/alert'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader } from '@/components/ui/card'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle, DialogTrigger } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { plateRegistry, plateRegistryKey, type PlateRegistration } from '../../data/plateRegistry'
import { PlateWells } from '../components/PlateWells'

const pageSize = 50
const initialPlate: PlateRegistration = { name: '', plate_format: 'PLATE_96', sample_type: 'DNA', plate_barcode: '' }
const formats: Record<string, string> = { PLATE_96: '96-well', PLATE_384: '384-well', TUBES: 'Tubes' }
const sampleTypes: Record<string, string> = { DNA: 'DNA', RNA: 'RNA', TISSUE: 'Tissue', MIXED: 'Mixed' }

export function Plates() {
  const [search, setSearch] = useState('')
  const [page, setPage] = useState(0)
  const [open, setOpen] = useState(false)
  const [draft, setDraft] = useState(initialPlate)
  const pending = useRef<{ key: string; id: string } | null>(null)
  const queryClient = useQueryClient()
  const plates = useQuery({
    queryKey: [...plateRegistryKey, search, page],
    queryFn: ({ signal }) => plateRegistry.list(search.trim(), pageSize + 1, page * pageSize, signal),
  })
  const save = useMutation({
    mutationFn: ({ value, id }: { value: PlateRegistration; id: string }) => plateRegistry.register(value, id),
    onSuccess: async () => {
      pending.current = null
      setDraft(initialPlate)
      setSearch('')
      setPage(0)
      setOpen(false)
      await queryClient.invalidateQueries({ queryKey: plateRegistryKey })
    },
  })

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    const value = { ...draft, name: draft.name.trim(), plate_barcode: draft.plate_barcode.trim() }
    if (!value.name || save.isPending) return
    const key = JSON.stringify(value)
    if (pending.current?.key !== key) pending.current = { key, id: crypto.randomUUID() }
    save.mutate({ value, id: pending.current.id })
  }

  return <div className="space-y-6">
    <div className="flex flex-wrap items-center justify-between gap-4">
      <h1 className="text-2xl font-bold">Sample Plates</h1>
      <Dialog open={open} onOpenChange={next => { if (!save.isPending) setOpen(next) }}>
        <DialogTrigger asChild><Button>New Plate</Button></DialogTrigger>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>Register Plate</DialogTitle>
            <DialogDescription>Record the format and barcode of a genotyping plate.</DialogDescription>
          </DialogHeader>
          <form className="space-y-4" onSubmit={submit}>
            <div className="space-y-2">
              <Label htmlFor="plate-name">Plate Name</Label>
              <Input id="plate-name" required maxLength={120} value={draft.name} disabled={save.isPending}
                onChange={event => setDraft({ ...draft, name: event.target.value })} />
            </div>
            <div className="grid grid-cols-2 gap-4">
              <div className="space-y-2">
                <Label htmlFor="plate-format">Plate Format</Label>
                <Select value={draft.plate_format} disabled={save.isPending}
                  onValueChange={value => setDraft({ ...draft, plate_format: value })}>
                  <SelectTrigger id="plate-format"><SelectValue /></SelectTrigger>
                  <SelectContent>{Object.entries(formats).map(([value, label]) =>
                    <SelectItem key={value} value={value}>{label}</SelectItem>)}</SelectContent>
                </Select>
              </div>
              <div className="space-y-2">
                <Label htmlFor="plate-sample-type">Sample Type</Label>
                <Select value={draft.sample_type} disabled={save.isPending}
                  onValueChange={value => setDraft({ ...draft, sample_type: value })}>
                  <SelectTrigger id="plate-sample-type"><SelectValue /></SelectTrigger>
                  <SelectContent>{Object.entries(sampleTypes).map(([value, label]) =>
                    <SelectItem key={value} value={value}>{label}</SelectItem>)}</SelectContent>
                </Select>
              </div>
            </div>
            <div className="space-y-2">
              <Label htmlFor="plate-barcode">Barcode</Label>
              <Input id="plate-barcode" maxLength={120} value={draft.plate_barcode} disabled={save.isPending}
                onChange={event => setDraft({ ...draft, plate_barcode: event.target.value })} />
            </div>
            {save.isError && <p role="alert" className="text-sm text-destructive">{save.error.message}</p>}
            <DialogFooter>
              <Button type="button" variant="outline" disabled={save.isPending} onClick={() => setOpen(false)}>Cancel</Button>
              <Button type="submit" disabled={save.isPending || !draft.name.trim()}>
                {save.isPending ? 'Registering…' : 'Create Plate'}
              </Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>
    </div>
    <Input aria-label="Search plates" placeholder="Search by name or barcode" className="max-w-md" value={search}
      onChange={event => { setSearch(event.target.value); setPage(0) }} />
    {save.isSuccess && <p role="status" className="text-sm">Plate registered.</p>}
    {plates.isPending && <p role="status">Loading plates…</p>}
    {plates.isError && <Alert variant="destructive">
      <AlertDescription className="flex items-center gap-4">
        <span>Unable to load plates.</span>
        <Button type="button" variant="outline" size="sm" onClick={() => void plates.refetch()}>Retry</Button>
      </AlertDescription>
    </Alert>}
    {plates.data?.length === 0 && <p className="text-muted-foreground">No plates found.</p>}
    <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
      {plates.data?.slice(0, pageSize).map(plate => {
        const registered = typeof plate.registered_at_ms === 'number' ? new Date(plate.registered_at_ms) : null
        return <Card key={plate.id}>
          <CardHeader>
            <div className="flex items-start justify-between gap-4">
              <div>
                <h2 className="text-lg font-semibold leading-none">{plate.name}</h2>
                {plate.plate_barcode && <CardDescription>{plate.plate_barcode}</CardDescription>}
              </div>
              {plate.plate_format && <Badge>{formats[plate.plate_format] ?? plate.plate_format}</Badge>}
            </div>
          </CardHeader>
          <CardContent>
            <dl className="space-y-2 text-sm">
              {plate.sample_type && <div><dt className="text-muted-foreground">Sample Type</dt>
                <dd>{sampleTypes[plate.sample_type] ?? plate.sample_type}</dd></div>}
              {plate.registered_by && <div><dt className="text-muted-foreground">Registered By</dt>
                <dd>{plate.registered_by.email || plate.registered_by.subject}</dd></div>}
              {registered && <div><dt className="text-muted-foreground">Registered On</dt>
                <dd><time dateTime={registered.toISOString()}>{registered.toLocaleString()}</time></dd></div>}
            </dl>
            {plate.plate_format === 'PLATE_96' && <div className="mt-4"><PlateWells plate={plate} /></div>}
          </CardContent>
        </Card>
      })}
    </div>
    {(page > 0 || (plates.data?.length ?? 0) > pageSize) && <nav className="flex items-center gap-3" aria-label="Plate pages">
      <Button type="button" variant="outline" disabled={page === 0} onClick={() => setPage(page - 1)}>Previous</Button>
      <span>Page {page + 1}</span>
      <Button type="button" variant="outline" disabled={(plates.data?.length ?? 0) <= pageSize} onClick={() => setPage(page + 1)}>Next</Button>
    </nav>}
  </div>
}
