import { useState, type FormEvent } from 'react'
import { Navigate, Link, useNavigate, useParams } from 'react-router-dom'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { accessionCatalogKey, accessionCatalogReader } from '@/capabilities/seed-bank'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { sampleRegistry, sampleRegistryKey } from '../../data/sampleRegistry'

const pageSize = 50

function SampleRegistration() {
  const navigate = useNavigate()
  const queryClient = useQueryClient()
  const [name, setName] = useState('')
  const [search, setSearch] = useState('')
  const [page, setPage] = useState(0)
  const [accession, setAccession] = useState('')
  const catalog = useQuery({
    queryKey: [...accessionCatalogKey, 'sample-picker', search, page],
    queryFn: () => accessionCatalogReader.list(search.trim(), pageSize, page * pageSize),
  })
  const save = useMutation({
    mutationFn: () => sampleRegistry.register({ name: name.trim(), germplasm_id: accession }),
    onSuccess: async sample => {
      await Promise.all([
        queryClient.invalidateQueries({ queryKey: sampleRegistryKey }),
        queryClient.invalidateQueries({ queryKey: ['samples'] }),
      ])
      navigate(`/samples/${sample.id}`)
    },
  })

  function changePage(next: number) {
    setPage(next)
    setAccession('')
  }

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (name.trim() && accession && !save.isPending) save.mutate()
  }

  return <Card className="mx-auto max-w-2xl">
    <CardHeader><CardTitle><h1 className="text-2xl">New Sample</h1></CardTitle></CardHeader>
    <CardContent>
      <form onSubmit={submit} className="space-y-4">
        <fieldset disabled={save.isPending} className="space-y-4">
          <div className="space-y-2">
            <Label htmlFor="sample-name">Sample Name</Label>
            <Input id="sample-name" value={name} maxLength={120} required onChange={event => setName(event.target.value)} />
          </div>
          <div className="space-y-2">
            <Label htmlFor="sample-accession-search">Search Seed Bank Accessions</Label>
            <Input id="sample-accession-search" value={search} onChange={event => {
              setSearch(event.target.value)
              changePage(0)
            }} />
          </div>
          <div className="space-y-2">
            <Label htmlFor="sample-accession">Accession</Label>
            <select id="sample-accession" className="h-10 w-full rounded-md border bg-background px-3" required
              value={accession} onChange={event => setAccession(event.target.value)}>
              <option value="">Choose an active accession</option>
              {catalog.data?.data.filter(item => item.lifecycle_status === 'active').map(item =>
                <option key={item.id} value={item.id}>{item.number}{item.name && ` — ${item.name}`}</option>)}
            </select>
            {catalog.isPending && <p role="status" className="text-sm">Loading accessions…</p>}
            {catalog.isError && <p role="alert">Unable to load Seed Bank accessions.</p>}
            {(page > 0 || (catalog.data?.pagination.total ?? 0) > pageSize) && <div className="flex items-center gap-3">
              <Button type="button" variant="outline" size="sm" disabled={page === 0} onClick={() => changePage(page - 1)}>Previous</Button>
              <span>Page {page + 1}</span>
              <Button type="button" variant="outline" size="sm" disabled={(catalog.data?.pagination.total ?? 0) <= (page + 1) * pageSize}
                onClick={() => changePage(page + 1)}>Next</Button>
            </div>}
          </div>
          {save.isError && <p role="alert" className="text-destructive">{save.error.message}</p>}
          <div className="flex gap-3">
            <Button type="submit" disabled={!accession || !name.trim() || save.isPending}>{save.isPending ? 'Saving…' : 'Create Sample'}</Button>
            <Button variant="outline" asChild><Link to="/samples">Back to Samples</Link></Button>
          </div>
        </fieldset>
      </form>
    </CardContent>
  </Card>
}

export function SampleForm() {
  const { id } = useParams()
  return id ? <Navigate to={`/samples/${encodeURIComponent(id)}`} replace /> : <SampleRegistration />
}
