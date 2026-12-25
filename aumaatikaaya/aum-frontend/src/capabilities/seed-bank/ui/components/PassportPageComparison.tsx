import { useAccessionRead } from '../../hooks/useAccessionRead'
import { useQuery } from '@tanstack/react-query'
import { Button } from '@/shared/ui/button'
import { comparePassportPage, type PassportPageEntry } from '../../data/passportComparison'

type Props = {
  batchId: string
  entries: PassportPageEntry[]
  scope: string
  search: string
  page: number
}

export function PassportPageComparison({ batchId, entries, scope, search, page }: Props) {
  const read = useAccessionRead()
  const check = useQuery({
    queryKey: ['seed-bank', 'passport-page-comparison', scope, batchId, search, page, entries.map(({ id, number }) => [id, number])],
    queryFn: ({ signal }) => read(comparePassportPage(batchId, entries, signal)),
    enabled: false,
    retry: false,
    gcTime: 0,
  })
  const busy = check.fetchStatus !== 'idle'
  const results = !busy && check.isSuccess ? check.data : undefined
  const mismatches = results?.filter(entry => entry.differences.length).length
  return (
    <section aria-labelledby="page-comparison" className="space-y-2 border-t pt-3">
      <h2 id="page-comparison" className="font-semibold">BrAPI page comparison</h2>
      <p>Check only the accessions shown below. This reads each saved passport and its BrAPI record for your account.</p>
      <Button type="button" variant="outline" disabled={busy} onClick={() => void check.refetch()}>
        {busy ? 'Comparing…' : 'Compare this page with BrAPI'}
      </Button>
      {check.isPaused && <p role="status">Waiting for a connection.</p>}
      {!busy && check.isError && <p role="alert" className="text-destructive">
        Could not compare every accession. Check your access and reload the page before trying again.
      </p>}
      {results && <>
        <p role="status" className="font-medium">
          Checked {results.length} of {entries.length} on this page · {results[0].profile} profile · {mismatches} with differences
        </p>
        <p className="text-muted-foreground">Review omitted fields against your sharing policy. Open an accession below to compare the values.</p>
        <ul aria-label="Compared accessions" className="divide-y">
          {results.map(entry => (
            <li key={entry.id} className="grid gap-1 py-2 sm:grid-cols-3">
              <div className="break-all font-medium">{entry.number}</div>
              {entry.differences.length
                ? <p className="break-words font-medium text-destructive">Differs in {entry.differences.join(', ')}</p>
                : <p>Returned values match</p>}
              <p className="break-words">{entry.omissions.length
                ? 'Omitted by BrAPI — ' + entry.omissions.join(', ') : 'No saved fields omitted'}</p>
              <details className="break-all text-xs sm:col-span-3">
                <summary className="cursor-pointer text-primary">Identifiers and read receipts</summary>
                <p>Accession <code>{entry.id}</code></p>
                <p>Seed Bank <code aria-label="Seed Bank read receipt">{entry.nativeReceipt}</code></p>
                <p>BrAPI {entry.brapiReceipt
                  ? <code aria-label="BrAPI read receipt">{entry.brapiReceipt}</code>
                  : 'Compatibility reads have no passport receipt.'}</p>
              </details>
            </li>
          ))}
        </ul>
      </>}
    </section>
  )
}
