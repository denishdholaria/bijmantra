import { useRef, useState, type FormEvent } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Link, useLocation, useNavigate, useSearchParams } from 'react-router-dom'
import { accessionCatalogReader } from '../../data/accessionCatalog'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { useAuthStore } from '@/platform/auth/auth'
import { seedLotCatalog, seedLotCatalogKey, seedLotScope, type LotRegistrationInput } from '../../data/seedLotCatalog'

function registrationScope(auth: ReturnType<typeof useAuthStore.getState>) {
  return auth.user?.permissions?.includes('germplasm:accession:write') ? seedLotScope(auth) : null
}

export default function RegisterSeedLot() {
  const [params] = useSearchParams()
  const { search, hash } = useLocation()
  const scope = useAuthStore(registrationScope)
  const id = params.get('germplasmDbId')
  return <section className="mx-auto max-w-xl space-y-5 p-6">
    <Link className="text-primary underline" to={{ pathname: '/seed-bank/lots', search, hash }}>
      Back to Research Seed Lots
    </Link>
    <h1 className="text-2xl font-semibold">Register seed lot</h1>
    <p>An accession identifies germplasm. A lot identifies one physical batch of that accession.
      Record the opening stocktake separately after registration.</p>
    {!scope ? <p role="alert">Registration requires accession read and write permissions.</p>
      : id ? <RegistrationForm key={scope + id} id={id} scope={scope} />
        : <ChooseAccession key={scope} scope={scope} />}
  </section>
}

function ChooseAccession({ scope }: { scope: string }) {
  const [search, setSearch] = useState('')
  const [offset, setOffset] = useState(0)
  const limit = 20
  const entries = useQuery({
    queryKey: [...seedLotCatalogKey(scope), 'choices', search, offset],
    queryFn: ({ signal }) => accessionCatalogReader.list(search, limit, offset, null, signal),
    retry: false,
  })
  return <>
    <Label htmlFor="find-accession">Find an accession by number or name</Label>
    <Input id="find-accession" type="search" value={search}
      onChange={event => { setSearch(event.target.value); setOffset(0) }} />
    {entries.isPending && <p role="status">Loading accessions…</p>}
    {entries.isError && <p role="alert">Could not load accessions. {entries.error.message}</p>}
    {entries.isSuccess && <>
      {!entries.data.data.length && <p>No matching accessions.</p>}
      <ul className="divide-y">
        {entries.data.data.map(item => <li className="py-2" key={item.id}>
          {item.lifecycle_status === 'active'
            ? <Link className="text-primary underline" to={'?germplasmDbId=' + encodeURIComponent(item.id)}>
              {item.number} {item.name}
            </Link>
            : <span>{item.number} · Retired</span>}
        </li>)}
      </ul>
      <div className="flex gap-2">
        {offset > 0 && <Button variant="outline" onClick={() => setOffset(offset - limit)}>Previous</Button>}
        {offset + limit < entries.data.pagination.total &&
          <Button variant="outline" onClick={() => setOffset(offset + limit)}>Next</Button>}
      </div>
    </>}
  </>
}

function RegistrationForm({ id, scope }: { id: string; scope: string }) {
  const navigate = useNavigate()
  const { search, hash } = useLocation()
  const cache = useQueryClient()
  const attempt = useRef<LotRegistrationInput | null>(null)
  const accession = useQuery({
    queryKey: [...seedLotCatalogKey(scope), 'accession', id],
    queryFn: () => accessionCatalogReader.get(id),
    retry: false,
  })
  const save = useMutation({
    mutationFn: (input: LotRegistrationInput) => {
      if (registrationScope(useAuthStore.getState()) !== scope) throw new Error('Reopen the accession in your current organization.')
      return seedLotCatalog.register(input)
    },
    onSuccess: saved => {
      if (registrationScope(useAuthStore.getState()) !== scope) return
      void cache.invalidateQueries({ queryKey: seedLotCatalogKey(scope) })
      navigate({ pathname: '/seed-bank/lots/' + saved.lot_id, search, hash }, { replace: true })
    },
  })

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (save.isPending) return
    const data = new FormData(event.currentTarget)
    const lot_number = String(data.get('lot') ?? '').trim()
    const reason = String(data.get('reason') ?? '').trim()
    if (attempt.current?.lot_number !== lot_number || attempt.current.reason !== reason) {
      attempt.current = { request_id: crypto.randomUUID(), accession_id: id, lot_number, reason }
    }
    save.mutate(attempt.current)
  }

  if (accession.isPending) return <p role="status">Checking accession…</p>
  if (accession.isError) return <p role="alert">Could not verify this accession. {accession.error.message}</p>
  return <>
    <div className="rounded-md border p-4">
      <p className="font-semibold">{accession.data.number} {accession.data.name}</p>
      <Link to="/seed-bank/lots/new" className="text-sm text-primary underline">Choose another accession</Link>
    </div>
    {accession.data.lifecycle_status !== 'active'
      ? <p role="alert">Choose an active accession to register a lot.</p>
      : <form onSubmit={submit}>
        <fieldset disabled={save.isPending} className="space-y-4">
          <Label htmlFor="lot">Lot number</Label>
          <Input name="lot" id="lot" required maxLength={128} pattern=".*\S.*" />
          <Label htmlFor="reason">Registration reason</Label>
          <Input name="reason" id="reason" required maxLength={240} pattern=".*\S.*" />
          <Button type="submit">{save.isPending ? 'Registering…' : 'Register seed lot'}</Button>
        </fieldset>
        {save.isError && <p role="alert">Registration could not be confirmed. {save.error.message}</p>}
      </form>}
  </>
}
