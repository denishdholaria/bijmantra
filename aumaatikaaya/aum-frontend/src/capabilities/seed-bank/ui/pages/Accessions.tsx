import { useQuery } from '@tanstack/react-query'
import { AccessionReadAccess } from '../components/AccessionReadAccess'
import { accessionScope, canReadAccessions, canWriteAccessions, useAccessionRead } from '../../hooks/useAccessionRead'
import { usePassportExport } from '../../hooks/usePassportExport'
import { Link, useSearchParams } from 'react-router-dom'
import { Alert, AlertDescription } from '@/shared/ui/alert'
import { Button } from '@/shared/ui/button'
import { Input } from '@/shared/ui/input'
import { Label } from '@/shared/ui/label'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/ui/table'
import { accessionCatalog, accessionCatalogKey } from '../../data/accessionCatalog'
import { PassportBatchExport } from '../components/PassportBatchExport'
import { useAuthStore } from '@/platform/auth/auth'
import { passportPageSize as pageSize } from '../../data/passportComparison'
import { PassportBatchComparison } from '../components/PassportBatchComparison'
import { PassportPageComparison } from '../components/PassportPageComparison'

function WriteActions() {
  const canWrite = useAuthStore(canWriteAccessions)
  return canWrite ? <>
    <Button variant="outline" asChild><Link to="/seed-bank/accessions/new">Register accession</Link></Button>
    <Button asChild><Link to="/seed-bank/accessions/import">Import CSV</Link></Button>
  </> : null
}

export function Accessions() {
  const canRead = useAuthStore(canReadAccessions)
  return <>
    <AccessionReadAccess><Catalogue /></AccessionReadAccess>
    {!canRead && <div className="mt-4 flex flex-wrap gap-2"><WriteActions /></div>}
  </>
}

function Catalogue() {
  const scope = useAuthStore(accessionScope)
  const read = useAccessionRead()
  const [params, setParams] = useSearchParams()
  const search = (params.get('search') ?? '').trim()
  const importBatchId = params.get('import_batch_id')
  const batchFilter: Record<string, string> = importBatchId === null ? {} : { import_batch_id: importBatchId }
  const requestedPage = Number(params.get('page'))
  const page = Number.isInteger(requestedPage) && requestedPage > 0 && requestedPage <= 1_000_000 ? requestedPage : 1
  const catalog = useQuery({
    queryKey: [...accessionCatalogKey, scope, search, page, importBatchId],
    queryFn: ({ signal }) => read(accessionCatalog.list(search, pageSize, (page - 1) * pageSize, importBatchId, signal)),
    retry: false,
    gcTime: 0,
  })
  const total = catalog.isSuccess ? catalog.data.pagination.total : 0
  const passportExport = usePassportExport()

  function openPage(next: number) {
    setParams({ ...batchFilter, ...(search ? { search } : {}), page: String(next) })
  }

  return (
    <section className="space-y-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h1 className="text-2xl font-semibold">Accessions</h1>
        <div className="flex flex-wrap gap-2">
          {importBatchId === null && catalog.isSuccess && (
            <Button variant="outline" disabled={passportExport.isPending} onClick={() => passportExport.mutate({ search })}>
              {passportExport.isPending ? 'Exporting passports…' : 'Export passport CSV'}
            </Button>
          )}
          <WriteActions />
        </div>
      </div>
      {importBatchId !== null && (
        <div className="space-y-2 rounded-md border p-3 text-sm">
          <p>Import batch <code className="break-all">{importBatchId}</code></p>
          <Link className="inline-block text-primary underline" to="/seed-bank/accessions">Show all accessions</Link>
          {total > 0 && <PassportBatchExport key={importBatchId} batchId={importBatchId} />}
          {catalog.isSuccess && !search && total > pageSize && catalog.data.data.length > 0 && (
            <PassportBatchComparison key={JSON.stringify([scope, importBatchId, page, total])}
              batchId={importBatchId} total={total} />
          )}
          {catalog.isSuccess && catalog.data.data.length > 0 && (
            <PassportPageComparison batchId={importBatchId} entries={catalog.data.data}
              scope={scope} search={search} page={page} />
          )}
        </div>
      )}
      <form className="flex flex-wrap items-end gap-2" onSubmit={(event) => {
        event.preventDefault()
        const value = String(new FormData(event.currentTarget).get('search') ?? '').trim()
        setParams({ ...batchFilter, ...(value ? { search: value } : {}) })
      }}>
        <div className="space-y-2">
          <Label htmlFor="accession-search">Search by accession number or name</Label>
          <Input key={search} id="accession-search" name="search" defaultValue={search} maxLength={256} />
        </div>
        <Button type="submit">Search</Button>
        {search && <Button type="button" variant="ghost" onClick={() => setParams(batchFilter)}>Clear search</Button>}
      </form>
      {importBatchId === null && passportExport.isError && <Alert variant="destructive"><AlertDescription>{passportExport.error.message}</AlertDescription></Alert>}
      {importBatchId === null && catalog.isSuccess && passportExport.data && (
        <div role="status" aria-label="Verified passport export" className="rounded-md border p-3 text-sm">
          <dl className="space-y-2">
            <div><dt className="text-muted-foreground">Verified export receipt</dt><dd className="break-all font-mono">{passportExport.data.id}</dd></div>
            <div><dt className="text-muted-foreground">SHA-256</dt><dd className="break-all font-mono">{passportExport.data.sha256}</dd></div>
          </dl>
        </div>
      )}
      {catalog.isPending && <p role="status">Loading accessions…</p>}
      {catalog.isError && (
        <Alert variant="destructive">
          <AlertDescription>
            <p>{catalog.error.message}</p>
            <Button className="mt-2" variant="outline" onClick={() => void catalog.refetch()}>Retry</Button>
          </AlertDescription>
        </Alert>
      )}
      {catalog.isSuccess && (
        <>
          {catalog.data.data.length === 0 ? <p>No accessions found.</p> : (
            <Table>
              <TableHeader><TableRow>
                <TableHead>Accession number</TableHead><TableHead>Name</TableHead><TableHead>Status</TableHead>
              </TableRow></TableHeader>
              <TableBody>
                {catalog.data.data.map((accession) => (
                  <TableRow key={accession.id}>
                    <TableCell>
                      <Link className="font-medium text-primary underline" to={{
                        pathname: `/seed-bank/accessions/${accession.id}`,
                        search: importBatchId === null ? '' : params.toString(),
                      }}>
                        {accession.number}
                      </Link>
                    </TableCell>
                    <TableCell>{accession.name ?? '—'}</TableCell>
                    <TableCell className="capitalize">{accession.lifecycle_status}</TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          )}
          {(page > 1 || total > pageSize) && (
            <nav aria-label="Accession pages" className="flex items-center gap-3">
              <Button variant="outline" disabled={page === 1} onClick={() => openPage(page - 1)}>Previous</Button>
              <span>Page {page} · {total} accessions</span>
              <Button variant="outline" disabled={page * pageSize >= total} onClick={() => openPage(page + 1)}>Next</Button>
            </nav>
          )}
        </>
      )}
    </section>
  )
}

export default Accessions
