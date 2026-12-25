import { useQuery } from '@tanstack/react-query'
import { Link, useParams } from 'react-router-dom'
import { accessionCatalogKey, accessionCatalogReader } from '@/capabilities/seed-bank'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { sampleRegistry, sampleRegistryKey } from '../../data/sampleRegistry'

export function SampleDetail() {
  const { id } = useParams()
  const sample = useQuery({
    queryKey: [...sampleRegistryKey, 'detail', id],
    queryFn: ({ signal }) => sampleRegistry.get(id ?? '', signal),
    enabled: !!id,
  })
  const accessionId = sample.data?.germplasm_id
  const accession = useQuery({
    queryKey: [...accessionCatalogKey, 'detail', accessionId],
    queryFn: () => accessionCatalogReader.get(accessionId ?? ''),
    enabled: !!accessionId,
  })

  return <div className="mx-auto max-w-2xl space-y-4">
    <Button variant="outline" asChild><Link to="/samples">Back to Samples</Link></Button>
    {sample.isPending && <p role="status">Loading sample…</p>}
    {sample.isError && <p role="alert">Unable to load the sample.</p>}
    {sample.data && <Card>
      <CardHeader><CardTitle><h1 className="text-2xl">{sample.data.name}</h1></CardTitle></CardHeader>
      <CardContent>
        <h2 className="font-semibold">Seed Bank Accession</h2>
        {accessionId ? <Link className="underline" to={`/seed-bank/accessions/${accessionId}`}>
          {accession.data ? [accession.data.number, accession.data.name].filter(Boolean).join(' — ') : 'Open Accession'}
        </Link> : <p className="text-muted-foreground">No accession linked.</p>}
      </CardContent>
    </Card>}
  </div>
}
