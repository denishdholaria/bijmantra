import { useState } from 'react'
import { useMutation } from '@tanstack/react-query'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { verifyStudyCsv } from '../../data/fieldMeasurements'

export function StudyCsvReview({ studyId, receiptId }: { studyId: string; receiptId: string }) {
  const [id, setId] = useState(receiptId)
  const [file, setFile] = useState<File | null>(null)
  const verify = useMutation({
    mutationFn: (source: File) => verifyStudyCsv(studyId, id.trim(), source),
    retry: false,
  })
  const result = verify.data
  return <section aria-label="Verify study CSV" className="rounded-md border p-3 text-sm">
    <details open={Boolean(receiptId)}>
      <summary className="cursor-pointer font-medium">Verify study CSV</summary>
      <p className="my-2">Keep the receipt ID with your CSV. Check the original file and see whether the study readings have changed.
        The file stays on this device.</p>
      <form className="space-y-2" onSubmit={event => {
        event.preventDefault()
        if (file && !verify.isPending) verify.mutate(file)
      }}>
        <Label htmlFor="study-export-id">Export receipt ID</Label>
        <Input required id="study-export-id" value={id} disabled={verify.isPending}
          onChange={event => { verify.reset(); setId(event.target.value) }} />
        <Label htmlFor="study-export-file">Study CSV file</Label>
        <Input required id="study-export-file" type="file" accept=".csv,text/csv" disabled={verify.isPending}
          onChange={event => { verify.reset(); setFile(event.target.files?.[0] ?? null) }} />
        <Button type="submit" variant="outline" disabled={!id.trim() || !file || verify.isPending}>
          {verify.isPending ? 'Checking…' : 'Verify CSV'}
        </Button>
      </form>
      {verify.isError && <p role="alert">Unable to verify this file. Check the study and receipt ID and try again.</p>}
      {result && <div role="status" className="mt-3 space-y-1 break-words">
        <p className="font-semibold">{result.matches ? 'File matches this export.' : 'File differs from this export.'}</p>
        <p>{result.measurement_count} exported readings · {result.changed + result.missing + result.added === 0
          ? 'Measurement revisions match.'
          : `${result.changed} changed, ${result.missing} missing, ${result.added} added since export.`}</p>
        <p>Exported by {result.actor_subject} ({result.actor_issuer}) on {new Date(result.recorded_at_ms).toLocaleString()}.</p>
        <p>Checked on {new Date(result.checked_at_ms).toLocaleString()}. The revision check covers readings, plots and accession IDs only.</p>
        <p>Export SHA-256 <code className="block break-all text-xs">{result.csv_sha256}</code></p>
      </div>}
    </details>
  </section>
}
