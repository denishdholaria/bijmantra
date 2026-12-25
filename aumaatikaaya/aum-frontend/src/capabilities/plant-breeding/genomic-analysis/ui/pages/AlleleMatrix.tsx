import { useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { Link, useSearchParams } from 'react-router-dom'
import { Button } from '@/components/ui/button'
import { Label } from '@/components/ui/label'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { matrixPage } from '../../data/matrixPage'
import { genotypeDatasets } from '../../data/genotype-datasets'

const selectClass = 'h-9 w-full rounded-md border border-input bg-background px-3 text-sm'

function tsvLabel(value: string) {
  const cleaned = value.replace(/[\t\r\n]+/g, ' ')
  return /^\s*[=+\-@＝＋－＠]/.test(cleaned) ? `'${cleaned}` : cleaned
}

function exportPage(columns: string[], rows: string[], cells: string[][]) {
  const lines = [['Variant', ...columns.map(tsvLabel)], ...rows.map((label, index) => [tsvLabel(label), ...cells[index]])]
  download('allele-matrix-page.tsv', lines.map(values => values.join('\t')).join('\n') + '\n', 'text/tab-separated-values')
}

function download(filename: string, content: string, type: string) {
  const url = URL.createObjectURL(new Blob([content], { type: type + ';charset=utf-8' }))
  const link = document.createElement('a')
  link.href = url
  link.download = filename
  link.click()
  URL.revokeObjectURL(url)
}

function Matrix({ id }: { id: string }) {
  const [variantPage, setVariantPage] = useState(0)
  const [callSetPage, setCallSetPage] = useState(0)
  const [size, setSize] = useState(25)
  const dataset = useQuery({
    queryKey: ['committed-genotype-dataset', id],
    queryFn: ({ signal }) => genotypeDatasets.detail(id, signal),
  })
  const matrix = useQuery({
    queryKey: ['genotype-matrix', id, variantPage, callSetPage, size],
    queryFn: ({ signal }) => genotypeDatasets.matrix(id, variantPage, callSetPage, size, signal),
  })
  const variants = useQuery({
    queryKey: ['genotype-variant-labels', id],
    queryFn: ({ signal }) => genotypeDatasets.variants(id, signal),
  })
  const callSets = useQuery({
    queryKey: ['genotype-sample-labels', id],
    queryFn: ({ signal }) => genotypeDatasets.callSets(id, signal),
  })
  const queries = [dataset, matrix, variants, callSets]
  const error = queries.find(query => query.isError)?.error
  if (!error && queries.some(query => query.isPending)) return <p role="status">Loading allele matrix…</p>
  const page = matrixPage({
    dataset: dataset.data?.result, matrix: matrix.data?.result,
    variants: variants.data?.result?.data, samples: callSets.data?.result?.data,
  }, id, variantPage, callSetPage, size)
  if (error || !page) return <div role="alert" className="space-y-2">
    <p className="text-destructive">{error?.message ?? 'Could not verify the dataset, sample order or genotype calls for this page.'}</p>
    <Button variant="outline" disabled={queries.some(query => query.isFetching)}
      onClick={() => queries.forEach(query => void query.refetch())}>Retry matrix</Button>
  </div>
  const view = page.matrix
  const columns = page.samples.map(sample => sample.callSetName)
  const rows = page.variants.map(variant => variant.variantNames[0])
  const cells = view.dataMatrices[0].dataMatrix
  const variantPages = view.pagination.find(axis => axis.dimension === 'VARIANTS')?.totalPages ?? 0
  const samplePages = view.pagination.find(axis => axis.dimension === 'CALLSETS')?.totalPages ?? 0

  return <div className="space-y-4">
    <div className="flex flex-wrap items-end justify-between gap-3">
      <div>
        <h2 className="text-lg font-semibold">{page.dataset.variantSetName}</h2>
        <p className="break-all text-sm text-muted-foreground">Assembly {page.dataset.additionalInfo.assemblyPUI}</p>
      </div>
      <div className="flex flex-wrap items-end gap-3">
        <div><Label htmlFor="genotype-axis-size">Page size per axis</Label>
          <select id="genotype-axis-size" value={size} className={selectClass} onChange={event => {
            setSize(Number(event.target.value))
            setVariantPage(0)
            setCallSetPage(0)
          }}>
            {[2, 10, 25, 50, 100].map(value => <option key={value}>{value}</option>)}
          </select>
        </div>
        <Button variant="outline" onClick={() => download('allele-matrix-page.json', JSON.stringify(page, null, 2), 'application/json')}>
          Export page JSON with IDs
        </Button>
        <Button variant="outline" disabled={!rows.length || !columns.length} onClick={() => exportPage(columns, rows, cells)}>Export page TSV</Button>
      </div>
    </div>
    <p className="text-sm text-muted-foreground">
      Variant page {variantPage + 1} of {variantPages} · Sample page {callSetPage + 1} of {samplePages}.
      {' '}JSON includes the displayed calls, sample and variant IDs, reference alleles and dataset manifest checksum.
    </p>
    <div className="rounded border">
      <Table aria-label="Genotype calls by variant and sample">
        <TableHeader><TableRow>
          <TableHead>Variant</TableHead>
          {columns.map((name, index) => <TableHead key={view.callSetDbIds[index]}>{name}</TableHead>)}
        </TableRow></TableHeader>
        <TableBody>{rows.map((name, row) => <TableRow key={view.variantDbIds[row]}>
          <th scope="row" className="whitespace-nowrap px-4 text-left font-medium">{name}</th>
          {columns.map((_, column) => <TableCell key={view.callSetDbIds[column]} className="font-mono">{cells[row][column]}</TableCell>)}
        </TableRow>)}</TableBody>
      </Table>
    </div>
    {(!rows.length || !columns.length) && <p>No variants or samples appear on this page.</p>}
    <div className="flex flex-wrap gap-2">
      <Button variant="outline" disabled={variantPage===0} onClick={() => setVariantPage(variantPage-1)}>Previous variants</Button>
      <Button variant="outline" disabled={variantPage+1>=variantPages} onClick={() => setVariantPage(variantPage+1)}>Next variants</Button>
      <Button variant="outline" disabled={callSetPage===0} onClick={() => setCallSetPage(callSetPage-1)}>Previous samples</Button>
      <Button variant="outline" disabled={callSetPage+1>=samplePages} onClick={() => setCallSetPage(callSetPage+1)}>Next samples</Button>
    </div>
  </div>
}

export function AlleleMatrix() {
  const [parameters, setParameters] = useSearchParams()
  const selected = parameters.get('dataset') ?? ''
  const sets = useQuery({
    queryKey: ['committed-genotype-datasets', 0],
    queryFn: ({ signal }) => genotypeDatasets.list(0, signal),
  })
  const chosen = useQuery({
    queryKey: ['committed-genotype-dataset', selected],
    queryFn: ({ signal }) => genotypeDatasets.detail(selected, signal),
    enabled: !!selected,
  })
  const options = sets.data?.result.data ?? []
  return <div className="space-y-5">
    <div className="flex flex-wrap items-center justify-between gap-3">
      <h1 className="text-2xl font-bold">Allele Matrix</h1>
      <Button asChild variant="outline"><Link to="/variantsets">Browse variant sets</Link></Button>
    </div>
    <div className="max-w-md">
      <Label htmlFor="matrix-variant-set">Variant set</Label>
      <select id="matrix-variant-set" className={selectClass} value={selected} onChange={event => {
        const next = new URLSearchParams(parameters)
        if (event.target.value) next.set('dataset', event.target.value)
        else next.delete('dataset')
        setParameters(next)
      }}>
        <option value="">Choose a variant set</option>
        {chosen.data && !options.some(option => option.variantSetDbId === selected) && <option value={selected}>{chosen.data.result.variantSetName}</option>}
        {options.map(option => <option key={option.variantSetDbId} value={option.variantSetDbId}>{option.variantSetName}</option>)}
      </select>
    </div>
    {sets.isError && <p role="alert" className="text-destructive">{sets.error.message}</p>}
    {selected && <Matrix key={selected} id={selected} />}
  </div>
}

export default AlleleMatrix
