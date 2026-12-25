import { useState } from 'react'
import { useQuery, useQueryClient } from '@tanstack/react-query'
import { Link } from 'react-router-dom'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle, DialogTrigger } from '@/components/ui/dialog'
import { useAuthStore } from '@/platform/auth/auth'
import { genotypeDatasets, type GenotypeDataset } from '../../data/genotype-datasets'
import { VcfDatasetImport } from '../components/VcfDatasetImport'

function DatasetCard({ dataset }: { dataset: GenotypeDataset }) {
  const [open, setOpen] = useState(false)
  const id = dataset.variantSetDbId
  const receipt = useQuery({
    queryKey: ['genotype-dataset-receipt', id],
    queryFn: ({ signal }) => genotypeDatasets.receipt(id, signal),
    enabled: open,
  })
  const source = receipt.data
  const callSets = useQuery({
    queryKey: ['genotype-sample-labels', id],
    queryFn: ({ signal }) => genotypeDatasets.callSets(id, signal),
    enabled: open && !!source,
  })
  const mappings = callSets.data?.result.data
  return <Card role="region" aria-label={dataset.variantSetName}>
    <CardHeader>
      <CardTitle>{dataset.variantSetName}</CardTitle>
      <CardDescription>{dataset.variantCount} variants · {dataset.callSetCount} samples · {dataset.additionalInfo.callCount} calls</CardDescription>
    </CardHeader>
    <CardContent className="space-y-3">
      <p className="break-all text-sm">Assembly {dataset.additionalInfo.assemblyPUI}</p>
      <div className="flex flex-wrap gap-2">
        <Button asChild variant="outline" size="sm"><Link to={`/allelematrix?dataset=${encodeURIComponent(id)}`}>Open allele matrix</Link></Button>
        <Button variant="outline" size="sm" aria-expanded={open} onClick={() => setOpen(value => !value)}>
          {open ? 'Hide receipt' : 'Review import receipt'}
        </Button>
      </div>
      {open && receipt.isPending && <p className="text-sm" role="status">Loading import receipt…</p>}
      {open && receipt.isError && <p className="text-sm text-destructive" role="alert">{receipt.error.message}</p>}
      {open && source && <>
        <dl aria-label="Import receipt" className="grid gap-x-3 gap-y-1 rounded border p-3 text-sm sm:grid-cols-[max-content_1fr]">
          <dt className="text-muted-foreground">Source</dt><dd>{source.source?.format ?? `Normalized genotype manifest v${source.manifest_version}`}</dd>
          {source.source && <>
            <dt className="text-muted-foreground">File SHA-256</dt><dd className="break-all font-mono">{source.source.sha256}</dd>
          </>}
          <dt className="text-muted-foreground">Manifest SHA-256</dt><dd className="break-all font-mono">{source.manifest_sha256}</dd>
          <dt className="text-muted-foreground">Recorded by</dt><dd className="break-all">{source.actor.email || source.actor.subject}</dd>
          <dt className="text-muted-foreground">Recorded at</dt>
          <dd><time dateTime={new Date(source.recorded_at_ms).toISOString()}>{new Date(source.recorded_at_ms).toLocaleString()}</time></dd>
        </dl>
        {callSets.isFetching && <p role="status" className="text-sm">Loading committed sample mappings…</p>}
        {!callSets.isFetching && (callSets.isError || (mappings && mappings.length !== source.sample_count)) &&
          <div role="alert" className="space-y-2 text-sm text-destructive">
            <p>Unable to load all {source.sample_count} committed sample mappings.</p>
            <Button type="button" size="sm" variant="outline" onClick={() => void callSets.refetch()}>Retry sample mappings</Button>
          </div>}
        {mappings && mappings.length === source.sample_count && <div className="overflow-x-auto rounded border">
          <table aria-label="Committed sample mapping" className="w-full text-left text-sm">
            <thead className="border-b"><tr>
              <th scope="col" className="p-2">{source.source ? 'VCF sample label' : 'Manifest sample label'}</th>
              <th scope="col" className="p-2">Registered sample ID</th>
            </tr></thead>
            <tbody>{mappings.map(sample => <tr key={sample.callSetDbId} className="border-b last:border-0">
              <th scope="row" className="break-all p-2 font-medium">{sample.callSetName}</th>
              <td className="break-all p-2 font-mono text-xs">
                <Link className="underline" to={`/samples/${encodeURIComponent(sample.sampleDbId)}`}>{sample.sampleDbId}</Link>
              </td>
            </tr>)}</tbody>
          </table>
        </div>}
      </>}
    </CardContent>
  </Card>
}

export function VariantSets() {
  const [page,setPage] = useState(0)
  const [importOpen, setImportOpen] = useState(false)
  const [imported, setImported] = useState<string>()
  const canWrite = useAuthStore(state => state.user?.permissions?.includes('genotyping.write'))
  const queryClient = useQueryClient()
  const sets = useQuery({
    queryKey: ['committed-genotype-datasets', page],
    queryFn: ({ signal }) => genotypeDatasets.list(page, signal),
  })
  return <div className="space-y-5">
    <div className="flex flex-wrap items-center justify-between gap-3">
      <h1 className="text-2xl font-bold">Variant Sets</h1>
      {canWrite && <Dialog open={importOpen} onOpenChange={setImportOpen}>
        <DialogTrigger asChild><Button>New VCF import</Button></DialogTrigger>
        <DialogContent className="max-h-[90vh] overflow-auto">
          <DialogHeader>
            <DialogTitle>Import a VCF dataset</DialogTitle>
            <DialogDescription>VCF 4.2 with a versioned reference, PASS biallelic SNPs, and diploid GT cells.</DialogDescription>
          </DialogHeader>
          <VcfDatasetImport saved={id => {
            setImported(id)
            setImportOpen(false)
            setPage(0)
            void queryClient.invalidateQueries({ queryKey: ['committed-genotype-datasets'] })
          }} />
        </DialogContent>
      </Dialog>}
    </div>
    {imported && <p role="status" className="text-sm">VCF imported. <Link className="underline" to={`/allelematrix?dataset=${encodeURIComponent(imported)}`}>Open imported allele matrix</Link></p>}
    {sets.isPending && <p role="status">Loading variant sets…</p>}
    {sets.isError && <div role="alert" className="space-y-2 text-destructive"><p>{sets.error.message}</p>
      <Button variant="outline" onClick={() => void sets.refetch()}>Retry</Button>
    </div>}
    {sets.data?.result.data.length === 0 && <p>No committed genotype datasets found.</p>}
    <div className="grid gap-4 lg:grid-cols-2">
      {sets.data?.result.data.map(dataset => <DatasetCard key={dataset.variantSetDbId} dataset={dataset} />)}
    </div>
    {(page > 0 || (sets.data?.metadata.pagination.totalPages ?? 0) > 1) && <div className="flex gap-2">
      <Button variant="outline" disabled={page===0} onClick={() => setPage(page-1)}>Previous variant sets</Button>
      <Button variant="outline" disabled={page+1 >= (sets.data?.metadata.pagination.totalPages ?? 0)} onClick={() => setPage(page+1)}>Next variant sets</Button>
    </div>}
  </div>
}

export default VariantSets
