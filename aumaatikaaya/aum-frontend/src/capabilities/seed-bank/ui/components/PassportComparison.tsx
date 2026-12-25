import { useAccessionRead } from '../../hooks/useAccessionRead'
import { useMutation } from '@tanstack/react-query'
import { Button } from '@/shared/ui/button'
import { readPassportComparison } from '../../data/passportComparison'

export function PassportComparison({ id }: { id: string }) {
  const read = useAccessionRead()
  const check = useMutation({
    mutationFn: () => read(readPassportComparison(id)),
    retry: false,
    gcTime: 0,
  })
  const result = check.data
  const differences = result?.rows.filter(row => row.status === 'Differs').length

  return (
    <section aria-labelledby="brapi-comparison" className="space-y-3 rounded-lg border p-4 text-sm">
      <h2 id="brapi-comparison" className="text-base font-semibold">BrAPI comparison</h2>
      <p>Check which saved values the BrAPI germplasm detail returns for your account. This reads both records again.</p>
      <Button type="button" variant="outline" disabled={check.isPending} onClick={() => check.mutate()}>
        {check.isPending ? 'Comparing…' : 'Compare with BrAPI'}
      </Button>
      {check.isError && <p role="alert" className="text-destructive">Could not compare both records. Check your access and try again.</p>}
      {result && (
        <>
          <p role="status" className={differences ? 'font-medium text-destructive' : 'font-medium'}>
            {result.profile} response · {differences ? `${differences} differing field${differences === 1 ? '' : 's'}` : 'All returned values match'}
          </p>
          <p className="text-muted-foreground">An omitted field may depend on the current server settings. This check does not approve sharing.</p>
          <div className="overflow-x-auto">
            <table className="w-full table-fixed text-left text-xs" aria-label="Compared passport fields">
              <thead><tr className="border-b">
                <th scope="col" className="w-[30%] pb-2">Field</th>
                <th scope="col" className="pb-2">Seed Bank</th>
                <th scope="col" className="pb-2">BrAPI</th>
                <th scope="col" className="w-[21%] pb-2">Result</th>
              </tr></thead>
              <tbody>{result.rows.map(row => (
                <tr key={row.field} className="border-b align-top">
                  <th scope="row" className="break-all py-2 pr-2 font-medium">{row.field}</th>
                  <td className="break-all py-2 pr-2">{row.saved ?? '—'}</td>
                  <td className="break-all py-2 pr-2">{row.returned ?? '—'}</td>
                  <td className={row.status === 'Differs' ? 'py-2 font-medium text-destructive' : 'py-2'}>{row.status}</td>
                </tr>
              ))}</tbody>
            </table>
          </div>
          <p className="text-xs text-muted-foreground">Display names use the saved name or accession number. Compatibility responses use the number for germplasmName.</p>
          <dl className="space-y-2 text-xs">
            <div><dt>Seed Bank read receipt</dt><dd className="break-all font-mono">{result.nativeReceipt}</dd></div>
            <div><dt>BrAPI read receipt</dt><dd className="break-all font-mono">{result.brapiReceipt ?? 'No BrAPI passport receipt'}</dd></div>
          </dl>
        </>
      )}
    </section>
  )
}
