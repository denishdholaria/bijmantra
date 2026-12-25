import { AccessionHistory } from '../components/AccessionHistory'
import { accessionScope, canReadAccessions, canWriteAccessions } from '../../hooks/useAccessionRead'
import { useRef, useState } from 'react'
import { useMutation, useQueryClient } from '@tanstack/react-query'
import { Link } from 'react-router-dom'
import { Button } from '@/shared/ui/button'
import { Input } from '@/shared/ui/input'
import { Label } from '@/shared/ui/label'
import { Alert, AlertDescription } from '@/shared/ui/alert'
import { ApiError } from '@/shared/lib/api-errors'
import { useAuthStore } from '@/platform/auth/auth'
import {
  accessionCatalog, accessionCatalogKey, accessionCsvSha256, accessionPassportKey, maxAccessionCsvBytes, maxPassportExchangeCsvBytes,
  expandedPassportCsvHeader, passportCsvHeader, type EnrichmentTarget, type PassportImportMode, type PassportPreviewRecord, type PassportVisibility,
} from '../../data/accessionCatalog'
import { PassportBatchExport } from '../components/PassportBatchExport'

type Upload = { file: File; mode: ImportMode; review?: string }
type ImportMode = 'basic' | PassportImportMode

export default function AccessionImport() {
  const scope = useAuthStore(accessionScope)
  const canWrite = useAuthStore(canWriteAccessions)
  if (!canWrite) return <p role="alert">Accession write permission is required to import a CSV.</p>
  return <ImportForm key={scope} scope={scope} />
}

function ImportForm({ scope }: { scope: string }) {
  const canRead = useAuthStore(canReadAccessions)
  const [file, setFile] = useState<File | null>(null)
  const [mode, setMode] = useState<ImportMode>('basic')
  const user = useAuthStore(state => state.user)
  const pending = useRef<{ storageKey: string; requestId: string; review?: string } | null>(null)
  const queryClient = useQueryClient()
  const preview = useMutation({
    mutationFn: async ({ file, mode }: { file: File; mode: PassportImportMode }) => {
      const result = await accessionCatalog.previewPassportImport(file, mode)
      if (!result.review_sha256 || !result.visibility || result.records?.length !== result.valid) {
        throw new Error('The server returned an incomplete review. If this continues, check the API version.')
      }
      // Null is an explicit write-only response. Missing or misaligned identities
      // must not be presented as a successful review.
      const { targets, records } = result
      if (mode === 'enrich' && targets !== null && (
        !targets || targets.length !== result.valid ||
        new Set(targets.map(target => target.accession_id)).size !== result.valid ||
        targets.some((target, index) => target.record !== records[index].record ||
          target.number !== records[index].number ||
          (records[index].name !== null && target.name !== records[index].name))
      )) {
        throw new Error('Could not match the reviewed accessions to the CSV records.')
      }
      return result
    },
  })
  const upload = useMutation({
    mutationFn: async ({ file, mode, review }: Upload) => {
      const digest = await accessionCsvSha256(file)
      if (accessionScope(useAuthStore.getState()) !== scope) throw new Error('Reopen the CSV with your current account.')
      const importScope = mode === 'basic' ? 'accession-import' : 'passport-import'
      const storageKey = `seed-bank:${importScope}:${user?.tenant_id ?? user?.organization_id}:${user?.id}:${mode}:${digest}`
      const active = pending.current?.storageKey === storageKey ? pending.current : undefined
      let requestId = active?.requestId ?? crypto.randomUUID()
      let fingerprint = review ?? active?.review
      try {
        // Keep the check attached to an uncertain submission even after reload.
        // Entries written by older clients contain the request UUID alone.
        const stored = sessionStorage.getItem(storageKey)
        if (stored) {
          const [id, prior] = stored.split(':')
          requestId = id
          fingerprint ??= prior
        }
        sessionStorage.setItem(storageKey, fingerprint ? requestId + ':' + fingerprint : requestId)
      } catch {
        // Keep the active attempt retryable when the browser has blocked storage.
      }
      pending.current = { storageKey, requestId, review: fingerprint }
      const receipt = mode === 'basic' ? await accessionCatalog.importFile(file, requestId)
        : await accessionCatalog.importPassport(file, mode, requestId, fingerprint)
      pending.current = null
      try {
        sessionStorage.removeItem(storageKey)
      } catch {
        // The committed receipt is valid regardless of browser storage availability.
      }
      return receipt
    },
    onSuccess: () => Promise.all([
      queryClient.invalidateQueries({ queryKey: accessionCatalogKey }),
      queryClient.invalidateQueries({ queryKey: accessionPassportKey }),
    ]),
  })
  const fileLimit = mode === 'basic' ? maxAccessionCsvBytes : maxPassportExchangeCsvBytes
  const fileTooLarge = file !== null && file.size > fileLimit
  const busy = upload.isPending || preview.isPending
  // A fresh selection may import directly. Once checked, keep the same review through retries.
  const reviewReady = preview.isIdle || preview.isSuccess
  const visibleReview = upload.isIdle ? preview.data : undefined
  const reviewConflict = upload.isError && upload.error instanceof ApiError && upload.error.statusCode === 409
    && Boolean(upload.variables?.review)
  const canSubmit = file && !fileTooLarge && !busy && !upload.isSuccess && reviewReady && !reviewConflict
  const header = mode === 'basic' ? 'number,name' : expandedPassportCsvHeader
  const template = encodeURIComponent(`${header}\n`)
  const records = visibleReview?.records
  const previewErrors = preview.error instanceof ApiError ? preview.error.responseData?.errors : undefined
  const rowMessages = Array.isArray(previewErrors)
    ? previewErrors.flatMap(issue => typeof issue?.message === 'string' ? [issue.message] : [])
    : []

  return (
    <section className="max-w-xl space-y-5">
      <Link className="text-primary underline" to="/seed-bank/accessions">Back to Accessions</Link>
      <h1 className="text-2xl font-semibold">Import accessions</h1>
      <p className="text-muted-foreground">
        Upload a UTF-8 CSV with up to 1,000 records and 256 KiB.
        {mode !== 'basic' && ' Seed Bank passport exports can be up to 2 MiB.'}
      </p>
      <form className="space-y-4" onSubmit={(event) => {
        event.preventDefault()
        if (file && canSubmit) {
          upload.mutate({ file, mode, review: preview.data?.review_sha256 })
        }
      }}>
        <div className="space-y-2">
          <Label htmlFor="accession-import-mode">Import mode</Label>
          <select id="accession-import-mode" value={mode} disabled={busy}
            className="block w-full rounded-md border border-input bg-background px-3 py-2"
            onChange={(event) => {
              const choice = event.target.value
              if (choice === 'basic' || choice === 'register' || choice === 'enrich') {
                setMode(choice)
                setFile(null)
                upload.reset()
                preview.reset()
              }
            }}>
            <option value="basic">Accession numbers and names</option>
            <option value="register">Register new accessions with passports</option>
            <option value="enrich">Add passports to existing accessions</option>
          </select>
          <p className="break-all text-sm text-muted-foreground">CSV header <code>{header}</code></p>
          {mode !== 'basic' && (
            <p className="text-sm text-muted-foreground">
              Use the verified crop name and a permanent HTTPS or urn:uuid identifier.
              {mode === 'enrich' && ' Match the exact existing accession number. Leave the name blank or use the recorded name.'}
              {' Taxonomy and origin are optional. Use a three-letter country code when origin is known. Supply both external reference fields together using a lowercase source namespace.'}
            </p>
          )}
          {mode !== 'basic' && (
            <p className="text-sm text-muted-foreground">
              Use Check CSV to review current BrAPI visibility. Confirm sharing approval before importing company data. The four-column passport template and original Seed Bank passport exports also work here.
            </p>
          )}
          <a href={`data:text/csv;charset=utf-8,${template}`} download={`${mode === 'basic' ? 'accessions' : 'accession-passports'}-template.csv`}
            className="text-primary underline">Download CSV template</a>
          {mode !== 'basic' && (
            <a href={`data:text/csv;charset=utf-8,${encodeURIComponent(`${passportCsvHeader}\n`)}`}
              download="accession-passports-required-fields.csv" className="ml-3 text-primary underline">Four-column template</a>
          )}
        </div>
        <div className="space-y-2">
          <Label htmlFor="accession-csv">Accession CSV</Label>
          <Input key={mode} id="accession-csv" type="file" accept=".csv,text/csv" required disabled={busy}
            onChange={(event) => {
              setFile(event.target.files?.[0] ?? null)
              upload.reset()
              preview.reset()
            }} />
        </div>
        {fileTooLarge && <Alert variant="destructive"><AlertDescription>
          {mode === 'basic' ? 'Choose a CSV no larger than 256 KiB.'
            : 'Choose a passport template up to 256 KiB or a Seed Bank passport export up to 2 MiB.'}
        </AlertDescription></Alert>}
        {upload.isError && <Alert variant="destructive"><AlertDescription>
          <p>{upload.error.message}</p>
          {upload.error instanceof ApiError && upload.error.isRetryable &&
            <p>Retry the same CSV in this tab to recover the import receipt.</p>}
        </AlertDescription></Alert>}
        {preview.isError && (
          <Alert variant="destructive">
            <AlertDescription>
              {rowMessages.length > 1 ? (
                <>
                  <p>Correct these CSV records and check the file again.</p>
                  <ul className="mt-2 list-disc space-y-1 pl-5">
                    {rowMessages.map(message => <li key={message}>{message}</li>)}
                  </ul>
                </>
              ) : <>
                <p>{preview.error.message}</p>
                <p>Run Check CSV again before importing this file.</p>
              </>}
            </AlertDescription>
          </Alert>
        )}
        {visibleReview && (
          <p role="status">{visibleReview.valid} {visibleReview.valid === 1 ? 'passport is' : 'passports are'} ready to import.</p>
        )}
        {records && records.length > 0 && <>
          <PassportReview records={records} targets={visibleReview?.targets} />
          {visibleReview?.visibility && <FieldReview records={records} visibility={visibleReview.visibility} />}
        </>}
        {upload.data && (
          <div role="status">
            <p>{upload.data.imported} {mode === 'basic'
              ? (upload.data.imported === 1 ? 'accession' : 'accessions')
              : (upload.data.imported === 1 ? 'passport' : 'passports')} imported.</p>
            {upload.data.batch_id && <p className="text-sm text-muted-foreground">Batch {upload.data.batch_id}</p>}
          </div>
        )}
        <div className="flex flex-wrap gap-2">
          {mode !== 'basic' && (
            <Button type="button" variant="outline" disabled={!file || fileTooLarge || busy || upload.isSuccess}
              onClick={() => {
                if (file) {
                  upload.reset()
                  preview.mutate({ file, mode })
                }
              }}>
              {preview.isPending ? 'Checking…' : 'Check CSV'}
            </Button>
          )}
          <Button type="submit" disabled={!canSubmit}>
            {upload.isPending ? 'Importing…' : 'Import CSV'}
          </Button>
        </div>
      </form>
      {canRead && mode !== 'basic' && upload.data?.batch_id && (
        <div className="space-y-2">
          <Link className="inline-block text-primary underline"
            to={`/seed-bank/accessions?import_batch_id=${encodeURIComponent(upload.data.batch_id)}`}>
            Review imported accessions
          </Link>
          <PassportBatchExport key={upload.data.batch_id} batchId={upload.data.batch_id} />
        </div>
      )}
    </section>
  )
}

function PassportReview({ records, targets }: {
  records: PassportPreviewRecord[]
  targets?: EnrichmentTarget[] | null
}) {
  const [selected, setSelected] = useState(0)
  const record = records[selected]
  const target = targets?.[selected]
  const retired = targets?.filter(row => row.lifecycle_status === 'retired').length ?? 0
  const fields = [
    ['Name from file', record.name],
    ['Crop', record.common_crop_name],
    ['Permanent identifier', record.germplasm_pui],
    ['Genus', record.genus],
    ['Species', record.species],
    ['Country of origin', record.country_of_origin_code],
    ['External reference source', record.external_reference_source],
    ['External reference ID', record.external_reference_id],
  ]

  return (
    <section aria-labelledby="passport-review" className="space-y-3 rounded-lg border p-4">
      <h2 id="passport-review" className="font-semibold">Review validated records</h2>
      {retired > 0 && <p className="text-sm font-medium">
        Retired accessions in this file: {retired}. Check the marked records before importing.
      </p>}
      <Label htmlFor="validated-passport-record">CSV record</Label>
      <select
        id="validated-passport-record"
        className="block w-full rounded-md border border-input bg-background px-3 py-2"
        value={selected}
        onChange={event => setSelected(Number(event.target.value))}
      >
        {records.map((item, index) => (
          <option value={index} key={item.record}>
            {item.number} · Record {item.record}{targets?.[index]?.lifecycle_status === 'retired' ? ' · Retired' : ''}
          </option>
        ))}
      </select>
      {targets === null && <p className="text-sm text-muted-foreground">
        Your account can check the CSV. Viewing the existing accessions requires accession read permission.
      </p>}
      {target && <div className="space-y-2 rounded-md bg-muted p-3 text-sm">
        <h3 className="font-semibold">Existing Seed Bank accession</h3>
        <dl className="grid gap-2 sm:grid-cols-2">
          <div>
            <dt className="text-muted-foreground">Display name after import</dt>
            <dd className="break-all font-medium">{target.name ?? target.number}</dd>
          </div>
          <div>
            <dt className="text-muted-foreground">Status</dt>
            <dd>{target.lifecycle_status === 'retired' ? 'Retired' : 'Active'}</dd>
          </div>
          <div className="sm:col-span-2">
            <dt className="text-muted-foreground">Accession UUID</dt>
            <dd><code className="break-all">{target.accession_id}</code></dd>
          </div>
        </dl>
        <p>Adding a passport preserves this accession’s name and status.</p>
        <AccessionHistory key={target.accession_id} id={target.accession_id} />
      </div>}
      <dl className="grid gap-3 text-sm sm:grid-cols-2">
        {fields.map(([label, value]) => (
          <div key={label}>
            <dt className="text-muted-foreground">{label}</dt>
            <dd className="break-all">{value ?? '—'}</dd>
          </div>
        ))}
      </dl>
    </section>
  )
}

function FieldReview({ records, visibility }: { records: PassportPreviewRecord[]; visibility: PassportVisibility }) {
  const passport = visibility.profile === 'passport'
  const namespaces = new Map<string, number>()
  for (const { external_reference_source: source } of records) {
    if (source) namespaces.set(source, (namespaces.get(source) ?? 0) + 1)
  }
  const supplied = (key: keyof PassportPreviewRecord) => records.filter(row => row[key]).length
  const allowed = (key: PassportVisibility['optional_fields'][number]) =>
    passport && visibility.optional_fields.includes(key)
  const fields: [string, number, boolean][] = [
    ['accessionNumber', records.length, true],
    ['defaultDisplayName', supplied('name'), true],
    ['commonCropName', records.length, passport],
    ['germplasmPUI', records.length, passport],
    ['genus', supplied('genus'), allowed('genus')],
    ['species', supplied('species'), allowed('species')],
    ['countryOfOriginCode', supplied('country_of_origin_code'), allowed('countryOfOriginCode')],
    ['externalReferences', supplied('external_reference_source'), allowed('externalReferences')],
  ]
  return (
    <section aria-labelledby="field-review" className="space-y-3 rounded-lg border p-4 text-sm">
      <h2 id="field-review" className="font-semibold">BrAPI field review</h2>
      <p>{passport ? 'Passport profile' : 'Compatibility profile'} · Current Germplasm list and detail responses for authorized readers.
        Import keeps all supplied fields in Seed Bank. Visibility can change with server settings.</p>
      <table className="w-full table-fixed text-left">
        <thead><tr className="border-b">
          <th className="w-[48%]" scope="col">BrAPI field</th>
          <th scope="col">CSV rows filled</th>
          <th scope="col">In BrAPI</th>
        </tr></thead>
        <tbody>{fields.map(([name, count, visible]) => (
          <tr key={name} className="border-b">
            <th scope="row" className="break-all py-1 font-mono text-xs font-normal">{name}</th>
            <td>{count}</td>
            <td>{count === 0 && name !== 'defaultDisplayName' ? 'No values' : visible ? 'Visible' : 'Withheld'}</td>
          </tr>
        ))}</tbody>
      </table>
      <p>BrAPI also returns the accession UUID. The display name uses the recorded name or accession number.
        A blank name during enrichment keeps the existing name.
        {passport ? ' germplasmName uses the same display name.' : ' germplasmName uses the accession number.'}</p>
      {namespaces.size > 0 ? <details open>
        <summary>External reference sources</summary>
        <ul className="max-h-28 overflow-auto break-all">
          {Array.from(namespaces, ([name, count]) => <li key={name}>{name} ({count})</li>)}
        </ul>
      </details> : <p>No external references in this file.</p>}
      <p>CSV SHA-256 <code className="block break-all text-xs">{visibility.source_sha256}</code></p>
    </section>
  )
}
