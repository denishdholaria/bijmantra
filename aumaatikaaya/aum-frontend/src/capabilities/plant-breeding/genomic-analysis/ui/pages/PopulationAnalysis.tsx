import { useState } from 'react'
import { useMutation, useQuery } from '@tanstack/react-query'
import { Link } from 'react-router-dom'
import { Button } from '@/components/ui/button'
import { useAuthStore } from '@/platform/auth/auth'
import { genotypeDatasets } from '../../data/genotype-datasets'
import { analysePopulation } from '../../data/measuredAnalysis'

function ScorePlot({ scores, names }: { scores: [number, number][]; names: string[] }) {
  const scale = 116 / Math.max(1e-12, ...scores.flat().map(Math.abs))
  return <svg viewBox="0 0 360 280" className="mx-auto w-full max-w-lg rounded border" role="img"
    aria-label="Principal component scores. The table below lists the plotted coordinates.">
    <g stroke="currentColor" opacity={0.3}><path d="M25 140H335 M180 18V263" /></g>
    <g fontSize="11" fill="currentColor"><text x="332" y="155">PC1</text><text x="187" y="16">PC2</text></g>
    {scores.map(([x, y], i) => <circle key={names[i]} cx={180 + x * scale} cy={140 - y * scale} r="4" className="fill-primary">
      <title>{names[i]} · {x.toFixed(5)}, {y.toFixed(5)}</title>
    </circle>)}
  </svg>
}

export function PopulationAnalysis({ title }: { title: string }) {
  const [text, setText] = useState('')
  const [dataset, setDataset] = useState('')
  const [page, setPage] = useState(0)
  const [reference, setReference] = useState(0)
  const canRead = useAuthStore(state => state.user?.permissions?.includes('genotyping.read'))
  const sets = useQuery({
    queryKey: ['committed-genotype-datasets', page],
    queryFn: ({ signal }) => genotypeDatasets.list(page, signal),
    enabled: Boolean(canRead),
  })
  const analysis = useMutation({ mutationFn: () => analysePopulation(text, dataset), retry: false })
  const result = analysis.data
  function reset() { analysis.reset(); setReference(0) }

  return <section className="max-w-4xl space-y-5">
    <h1 className="text-2xl font-bold">{title}</h1>
    <p>Explore genetic diversity and principal components using complete, biallelic diploid genotypes.
      Results are calculated on the server and are not saved as a research run.</p>
    <fieldset disabled={analysis.isPending} className="space-y-3 rounded-lg border p-4">
      <legend className="px-2 font-semibold">Genotype source</legend>
      {canRead && <>
        <label className="block" htmlFor="stored-set">Variant set</label>
        <select id="stored-set" className="w-full rounded border bg-background p-2" value={dataset}
          onChange={event => { setDataset(event.target.value); reset() }}>
          <option value="">Paste measurements</option>
          {sets.data?.result.data.map(row => <option key={row.variantSetDbId} value={row.variantSetDbId}>
            {row.variantSetName} · {row.callSetCount} samples · {row.variantCount} variants
          </option>)}
        </select>
        {sets.isError && <p role="alert">Could not load variant sets. <Button onClick={() => void sets.refetch()}>Retry</Button></p>}
        {(page > 0 || (sets.data?.metadata.pagination.totalPages ?? 0) > 1) && <div>
          <Button disabled={!page} onClick={() => { setPage(page - 1); setDataset(''); reset() }}>Previous sets</Button>
          <Button disabled={page + 1 >= (sets.data?.metadata.pagination.totalPages ?? 0)}
            onClick={() => { setPage(page + 1); setDataset(''); reset() }}>Next sets</Button>
        </div>}
      </>}
      {dataset ? <Link className="block underline" to={'/allelematrix?dataset=' + encodeURIComponent(dataset)}>Review source allele matrix</Link>
        : <>
          <label className="block font-medium" htmlFor="dosages">Sample dosages</label>
          <p id="format" className="text-sm text-muted-foreground">Paste tab-separated cells from a spreadsheet. Start with a header named <code>sample</code>,
            optionally <code>population</code>, then 2–128 marker names. Use one row per sample (3–128) with dosages of 0, 1 or 2. Leave out the population column for ungrouped samples.</p>
          <textarea id="dosages" aria-describedby="format" className="w-full rounded border bg-background p-3 font-mono" rows={6}
            value={text} onChange={event => { setText(event.target.value); reset() }} />
        </>}
      <Button disabled={analysis.isPending || (!dataset && !text.trim())} onClick={() => analysis.mutate()}>
        {analysis.isPending ? 'Calculating…' : 'Analyse genotypes'}
      </Button>
    </fieldset>
    {analysis.error && <p role="alert" className="text-destructive">{analysis.error.message}</p>}
    {result && <section aria-label="Genotype results" className="space-y-4">
      <h2 className="text-xl font-semibold">{result.names.length} samples · {result.count} markers</h2>
      <p className="break-all text-sm">{result.dataset ? 'Variant set ' + result.dataset + ' · Rows use call set IDs' : 'Pasted dosage matrix'}</p>
      <h3 className="font-semibold">Diversity across polymorphic markers</h3>
      <dl className="grid gap-3 sm:grid-cols-2">
        {Object.entries(result.metrics).map(([key, value]) => <div key={key} className="rounded border p-3">
          <dt className="capitalize">{key.replaceAll('_', ' ')}</dt><dd className="font-mono">{value.toFixed(5)}</dd>
        </div>)}
      </dl>
      {result.fst !== null && <p>Nei differentiation (Gst) · {result.fst.toFixed(5)}</p>}
      <h3 className="font-semibold">Principal components and pairwise distances</h3>
      {result.pca ? <p>Centered, unit-scaled marker columns. PC1 explains {(100 * result.pca.variance[0]).toFixed(2)}%
        and PC2 explains {(100 * result.pca.variance[1]).toFixed(2)}% of total variance.</p>
        : <p>No between-sample variation for PCA.</p>}
      {result.pca && <ScorePlot scores={result.pca.scores} names={result.names} />}
      <label className="block">Distance from
        <select className="ml-2 max-w-full rounded border bg-background p-2" value={reference} onChange={e => setReference(Number(e.target.value))}>
          {result.names.map((name, i) => <option key={name} value={i}>{name}</option>)}
        </select>
      </label>
      <p className="text-sm text-muted-foreground">Distance is the mean absolute dosage difference divided by two.</p>
      <div className="overflow-auto"><table className="w-full text-left text-sm">
        <thead><tr><th>Sample</th>{result.pca && <><th>PC1</th><th>PC2</th></>}<th>Distance</th></tr></thead>
        <tbody>{result.names.map((name, index) => <tr key={name} className="border-t">
          <th className="py-2">{name}</th>
          {result.pca?.scores[index].map((score, axis) => <td key={axis}>{score.toFixed(5)}</td>)}
          <td>{result.distances[reference * result.names.length + index].toFixed(5)}</td>
        </tr>)}</tbody>
      </table></div>
    </section>}
  </section>
}
