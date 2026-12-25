import { usePassportExport } from '../../hooks/usePassportExport'
import { Alert, AlertDescription } from '@/shared/ui/alert'
import { Button } from '@/shared/ui/button'

export function PassportBatchExport({ batchId }: { batchId: string }) {
  const download = usePassportExport()

  return (
    <div className="space-y-2">
      <Button type="button" variant="outline" disabled={download.isPending} onClick={() => download.mutate({ batchId })}>
        {download.isPending ? 'Exporting passports…' : 'Export imported passports'}
      </Button>
      {download.isError && <Alert variant="destructive"><AlertDescription>{download.error.message}</AlertDescription></Alert>}
      {download.data && (
        <div role="status" aria-label="Verified batch export" className="rounded-md border p-3 text-sm">
          <dl className="space-y-2">
            <div><dt className="text-muted-foreground">Verified export receipt</dt><dd className="break-all font-mono">{download.data.id}</dd></div>
            <div><dt className="text-muted-foreground">SHA-256</dt><dd className="break-all font-mono">{download.data.sha256}</dd></div>
          </dl>
        </div>
      )}
    </div>
  )
}
