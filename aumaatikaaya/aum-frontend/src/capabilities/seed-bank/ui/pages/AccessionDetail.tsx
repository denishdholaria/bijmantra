import { AccessionHistory } from '../components/AccessionHistory'
import { AccessionReadAccess } from '../components/AccessionReadAccess'
import { accessionScope, useAccessionRead } from '../../hooks/useAccessionRead'
import { useQuery } from '@tanstack/react-query'
import { Link, useParams, useSearchParams } from 'react-router-dom'
import { Alert, AlertDescription } from '@/shared/ui/alert'
import { accessionCatalog, accessionPassportKey } from '../../data/accessionCatalog'
import { useAuthStore } from '@/platform/auth/auth'
import { PassportSourceCheck } from '../components/PassportSourceCheck'
import { PassportComparison } from '../components/PassportComparison'
import { PassportBatchExport } from '../components/PassportBatchExport'

export function AccessionDetail() {
  const { id = '' } = useParams<{ id: string }>()
  return <AccessionReadAccess><Detail key={id} id={id} /></AccessionReadAccess>
}

function Detail({ id }: { id: string }) {
  const scope = useAuthStore(accessionScope)
  const read = useAccessionRead()
  const [params] = useSearchParams()
  const entry = useQuery({
    queryKey: ['seed-bank', 'accession-detail', scope, id],
    queryFn: ({ signal }) => read(accessionCatalog.get(id, signal)),
    retry: false,
    gcTime: 0,
    enabled: id !== '',
  })
  const passport = useQuery({
    queryKey: [...accessionPassportKey, scope, id],
    queryFn: ({ signal }) => read(accessionCatalog.passport(id, signal)),
    enabled: entry.isSuccess,
    retry: false,
    gcTime: 0,
  })
  const collection = useQuery({
    queryKey: ['seed-bank', 'field-collection', scope, id],
    queryFn: ({ signal }) => read(accessionCatalog.collection(id, signal)),
    enabled: entry.isSuccess,
    retry: false,
    gcTime: 0,
  })
  const identity = passport.isSuccess ? passport.data : null
  const creation = identity?.creation

  return (
    <section className="max-w-xl space-y-5">
      <Link className="text-primary underline" to={{
        pathname: '/seed-bank/accessions',
        search: params.has('import_batch_id') ? params.toString() : '',
      }}>Back to Accessions</Link>
      {entry.isPending && <p role="status">Loading accession…</p>}
      {entry.isError && <Alert variant="destructive"><AlertDescription>{entry.error.message}</AlertDescription></Alert>}
      {entry.isSuccess && (
        <>
          <h1 className="text-2xl font-semibold">{entry.data.number}</h1>
          <Link
            className="inline-block text-primary underline"
            to={{
              pathname: '/seed-bank/lots',
              search: new URLSearchParams({ germplasmDbId: entry.data.id }).toString(),
            }}
          >
            View linked seed lots
          </Link>
          <AccessionHistory key={scope + id} id={id} />
          <dl className="space-y-3">
            <div><dt className="text-muted-foreground">Name</dt><dd>{entry.data.name ?? '—'}</dd></div>
            <div><dt className="text-muted-foreground">Status</dt><dd className="capitalize">{entry.data.lifecycle_status}</dd></div>
            {identity && (
              <>
                {[
                  ['Crop', identity.common_crop_name],
                  ['Permanent identifier', identity.germplasm_pui],
                  ['Genus', identity.genus],
                  ['Species', identity.species],
                  ['Country of origin', identity.country_of_origin_code],
                  ['External reference source', identity.external_reference_source],
                  ['External reference ID', identity.external_reference_id],
                ].map(([label, value]) => value && (
                  <div key={label}><dt className="text-muted-foreground">{label}</dt><dd className="break-words">{value}</dd></div>
                ))}
              </>
            )}
          </dl>
          {collection.isError && <p role="alert">Could not load field collection details.</p>}
          {collection.isSuccess && collection.data && <section aria-label="Field collection" className="rounded-lg border p-4">
            <h2 className="font-semibold">Field collection</h2>
            <dl className="space-y-2 text-sm">
              {Object.entries(collection.data.details).filter(([, value]) => value !== null && value !== '').map(([key, value]) =>
                <div key={key}><dt className="capitalize text-muted-foreground">{key === 'id' ? 'Collection receipt' : key.replace(/[A-Z]/g, ' $&')}</dt>
                  <dd className="whitespace-pre-wrap break-words">{value}</dd></div>)}
              <div><dt>Recorded by</dt><dd>{collection.data.actor_subject} · {collection.data.actor_issuer}</dd></div>
              <div><dt>Recorded at</dt><dd>{new Date(collection.data.recorded_at).toLocaleString()}</dd></div>
            </dl>
          </section>}
          {creation && (
            <section aria-labelledby="passport-creation" className="space-y-3 rounded-lg border p-4">
              <h2 id="passport-creation" className="font-semibold">Passport creation</h2>
              <dl className="space-y-2 text-sm">
                <div>
                  <dt className="text-muted-foreground">Import mode</dt>
                  <dd>{creation.mode === 'register' ? 'Registered with accession' : 'Added to existing accession'}</dd>
                </div>
                <div>
                  <dt className="text-muted-foreground">Recorded by</dt>
                  <dd className="break-all">{creation.actor_subject}</dd>
                </div>
                <div>
                  <dt className="text-muted-foreground">Identity issuer</dt>
                  <dd className="break-all">{creation.actor_issuer}</dd>
                </div>
                <div>
                  <dt className="text-muted-foreground">Recorded at</dt>
                  <dd><time dateTime={creation.recorded_at}>{new Date(creation.recorded_at).toLocaleString()}</time></dd>
                </div>
                <div>
                  <dt className="text-muted-foreground">Import batch ID</dt>
                  <dd className="break-all">{creation.batch_id}</dd>
                </div>
                <div>
                  <dt className="text-muted-foreground">Source CSV SHA-256</dt>
                  <dd>{creation.source_sha256
                    ? <code className="break-all">{creation.source_sha256}</code>
                    : 'Checksum unavailable'}</dd>
                </div>
              </dl>
              {creation.source_sha256 && (
                <PassportSourceCheck key={JSON.stringify([scope, id, creation.batch_id, creation.source_sha256])}
                  expected={creation.source_sha256} />
              )}
              <Link className="inline-block text-primary underline"
                to={`/seed-bank/accessions?import_batch_id=${creation.batch_id}`}>Review imported accessions</Link>
              <PassportBatchExport key={creation.batch_id} batchId={creation.batch_id} />
            </section>
          )}
          {identity && <PassportComparison id={id} key={JSON.stringify([scope, id])} />}
          {passport.isPending && <p role="status">Loading passport…</p>}
          {passport.isSuccess && passport.data === null && <p className="text-muted-foreground">Passport details have yet to be recorded.</p>}
          {passport.isError && <Alert variant="destructive"><AlertDescription>{passport.error.message}</AlertDescription></Alert>}
        </>
      )}
    </section>
  )
}

export default AccessionDetail
