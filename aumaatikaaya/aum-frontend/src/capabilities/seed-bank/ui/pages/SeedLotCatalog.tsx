import { useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { Link, useLocation, useParams, useSearchParams } from 'react-router-dom'
import { Button } from '@/components/ui/button'
import { useAuthStore } from '@/platform/auth/auth'
import { ApiError } from '@/shared/lib/api-errors'
import { seedLotCatalog, seedLotCatalogKey, seedLotListKey, seedLotScope } from '../../data/seedLotCatalog'
import { SeedLotMovements } from '../components/seedlots/SeedLotMovements'

const registryPath = '/seed-bank/lots'

export default function SeedLotCatalog() {
  const scope = useAuthStore(seedLotScope)
  const { lotId } = useParams<{ lotId: string }>()
  const [params] = useSearchParams()
  const accessionId = params.get('germplasmDbId')
  if (!scope) return <p role="alert">Accession read permission is required to view research seed lots.</p>
  return lotId
    ? <SeedLotRecord key={scope + lotId} scope={scope} lotId={lotId} />
    : <SeedLotRecords key={scope + accessionId} scope={scope} accessionId={accessionId} />
}

function SeedLotRecords({ accessionId, scope }: { accessionId: string | null; scope: string }) {
  const { search, hash } = useLocation()
  const [page, setPage] = useState(0)
  const [filter, setFilter] = useState('')
  const canRegister = useAuthStore(state => state.user?.permissions?.includes('germplasm:accession:write'))
  const lots = useQuery({
    queryKey: seedLotListKey(scope, accessionId, page),
    queryFn: ({ signal }) => seedLotCatalog.list(page, accessionId, signal),
    retry: false,
  })
  const entries = lots.isSuccess ? lots.data.result.data : undefined
  const term = filter.trim().toLowerCase()
  const records = entries?.filter(lot => !term || [lot.seedLotDbId, lot.seedLotName,
    ...(lot.contentMixture ?? []).flatMap(item => [item.germplasmName, item.germplasmDbId])]
    .some(value => value.toLowerCase().includes(term)))
  const pagination = lots.isSuccess ? lots.data.metadata.pagination : undefined

  return (
    <section className="mx-auto max-w-4xl space-y-5 p-4 sm:p-6">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h1 className="text-2xl font-semibold">Research Seed Lots</h1>
        {canRegister && lots.isSuccess && (
          <Button asChild><Link to={{ pathname: '/seed-bank/lots/new', search, hash }}>Register seed lot</Link></Button>
        )}
      </div>
      {entries && entries.length > 0 && <div>
        <label htmlFor="find-lot">Filter this page by lot number, ID or accession</label>
        <input type="search" className="mt-1 w-full rounded-md border bg-background p-2"
          id="find-lot" value={filter} onChange={event => setFilter(event.target.value)} />
      </div>}
      {accessionId !== null && (
        <p className="text-sm text-muted-foreground">
          Filtered by accession.{' '}
          <Link className="text-primary underline" to={registryPath}>Show all seed lots</Link>
        </p>
      )}
      {lots.isPending && <p role="status">Loading registered seed lots…</p>}
      {lots.isError && (
        <div role="alert">
          <p>{lots.error instanceof ApiError && lots.error.statusCode === 403
            ? 'You do not have permission to view research seed lots.' : 'Could not load research seed lots.'}</p>
          <Button variant="outline" onClick={() => lots.refetch()}>Try again</Button>
        </div>
      )}
      {entries && entries.length > 0 && records?.length === 0 && <p>No matching lots on this page.</p>}
      {entries?.length === 0 && (
        <p>{accessionId === null ? 'No registered seed lots found.' : 'No registered seed lots linked to this accession.'}</p>
      )}
      {records && records.length > 0 && (
        <div className="overflow-x-auto rounded-md border">
          <table className="w-full text-left text-sm">
            <thead className="bg-muted/50">
              <tr>
                <th scope="col" className="px-4 py-3">Lot number</th>
                <th scope="col" className="px-4 py-3">Linked accession</th>
              </tr>
            </thead>
            <tbody>
              {records.map(lot => (
                <tr key={lot.seedLotDbId} className="border-t">
                  <td className="break-all px-4 py-3">
                    <Link className="text-primary underline" to={{ pathname: `${registryPath}/${lot.seedLotDbId}`, search, hash }}>
                      {lot.seedLotName}
                    </Link>
                  </td>
                  <td className="break-words px-4 py-3">{lot.contentMixture?.map(item => item.germplasmName).join(', ') || 'No accession linked'}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      {pagination && (page > 0 || pagination.totalPages > 1) && (
        <nav aria-label="Seed lot pages" className="flex items-center gap-3">
          <Button variant="outline" disabled={page === 0} onClick={() => setPage(page - 1)}>Previous</Button>
          <span>Page {page + 1} of {pagination.totalPages}</span>
          <Button variant="outline" disabled={page + 1 >= pagination.totalPages} onClick={() => setPage(page + 1)}>Next</Button>
        </nav>
      )}
    </section>
  )
}

function SeedLotRecord({ lotId, scope }: { lotId: string; scope: string }) {
  const { search, hash, state } = useLocation()
  const entry = useQuery({
    queryKey: [...seedLotCatalogKey(scope), 'detail', lotId],
    queryFn: ({ signal }) => seedLotCatalog.get(lotId, signal),
    retry: false,
  })
  const lot = entry.isError ? undefined : entry.data?.result
  const registration = useQuery({
    queryKey: [...seedLotCatalogKey(scope), 'registration', lotId],
    queryFn: ({ signal }) => seedLotCatalog.registration(lotId, signal),
    enabled: Boolean(lot),
    retry: false,
  })
  const receipt = registration.isSuccess ? registration.data : null

  return (
    <section className="mx-auto max-w-4xl space-y-5 p-4 sm:p-6">
      <Link className="text-primary underline" to={{ pathname: registryPath, search, hash }}>Back to Research Seed Lots</Link>
      {state?.explainLotCorrection && lot && (
        <p role="note" className="rounded-md border bg-muted/50 p-4 text-sm">
          This edit bookmark now opens the lot record. A custodian can record a stock correction
          with a reason under Stock movements. Each correction adds a receipt and keeps the lot identity unchanged.
        </p>
      )}
      {entry.isPending && <p role="status">Loading seed lot…</p>}
      {entry.isError && <p role="alert">Could not load this registered seed lot.</p>}
      {lot && (
        <>
          <h1 className="break-words text-2xl font-semibold">{lot.seedLotName}</h1>
          <dl className="space-y-4 rounded-md border p-4">
            <div>
              <dt className="text-sm text-muted-foreground">Seed lot ID</dt>
              <dd className="break-all font-mono text-sm">{lot.seedLotDbId}</dd>
            </div>
            <div>
              <dt className="text-sm text-muted-foreground">Linked accession</dt>
              {lot.contentMixture?.length ? lot.contentMixture.map(item => (
                <dd key={item.germplasmDbId}>
                  <Link className="text-primary underline" to={`/seed-bank/accessions/${item.germplasmDbId}`}>
                    {item.germplasmName}
                  </Link>
                </dd>
              )) : <dd>No accession linked</dd>}
            </div>
          </dl>
          {registration.isError && <p role="alert">Could not load registration history.</p>}
          {receipt && <section aria-label="Registration receipt" className="space-y-2 rounded-md border p-4">
            <h2 className="font-semibold">Registration receipt</h2>
            <dl className="space-y-2 break-words text-sm">
              <div><dt>Registered by</dt><dd>{receipt.actor_issuer} · {receipt.actor_subject}</dd></div>
              <div><dt>Registered at</dt><dd>{new Date(receipt.recorded_at_ms).toISOString()}</dd></div>
              <div><dt>Reason</dt><dd>{receipt.reason}</dd></div>
              <div><dt>Request ID</dt><dd className="font-mono">{receipt.request_id}</dd></div>
            </dl>
          </section>}
          {(lot.contentMixture?.length ?? 0) > 1
            ? <p>Stock movements require a single linked accession.</p>
            : <SeedLotMovements lotId={lot.seedLotDbId} accessionId={lot.contentMixture?.[0]?.germplasmDbId} />}
        </>
      )}
    </section>
  )
}
