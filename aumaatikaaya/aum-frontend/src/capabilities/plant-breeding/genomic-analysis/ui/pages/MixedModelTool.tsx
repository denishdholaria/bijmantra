import { useState } from 'react'
import { useMutation } from '@tanstack/react-query'
import { Button } from '@/components/ui/button'
import { estimateVariance } from '../../data/measuredAnalysis'

export default function MixedModelTool() {
  const [text, setText] = useState('')
  const fit = useMutation({ mutationFn: () => estimateVariance(text), retry: false })
  return <section className="max-w-3xl space-y-4">
    <h1 className="text-2xl font-bold">Mixed Model Analysis</h1>
    <p>Estimate variance components by restricted maximum likelihood (REML). This model uses a fixed intercept,
      independent random genotype effects and independent residuals. Use a single environment and one trait in consistent units.</p>
    <p className="text-sm text-muted-foreground">Exploratory calculation only. The server does not save this result or estimate individual breeding values.</p>
    <label htmlFor="measurements" className="block font-semibold">Replicated observations</label>
    <p id="measurement-format">Paste two tab-separated columns headed <code>genotype</code> and <code>value</code>.
      Include at least two genotypes and two readings per genotype, up to 100 readings total.</p>
    <textarea id="measurements" aria-describedby="measurement-format" rows={8} disabled={fit.isPending} value={text}
      className="w-full rounded border bg-background p-3 font-mono" onChange={event => { setText(event.target.value); fit.reset() }} />
    <Button disabled={!text.trim() || fit.isPending} onClick={() => fit.mutate()}>
      {fit.isPending ? 'Estimating…' : 'Estimate variance'}
    </Button>
    {fit.isError && <p role="alert">Could not estimate variance. {fit.error.message}</p>}
    {fit.data && <section aria-label="REML estimates" className="space-y-2 rounded-lg border p-4">
      <h2 className="font-semibold">{fit.data.observations} readings · {fit.data.genotypes} genotypes</h2>
      <p>Genotype variance · {fit.data.var_a.toPrecision(6)}</p>
      <p>Residual variance · {fit.data.var_e.toPrecision(6)}</p>
      <p>Variances are in squared trait units. Solver iterations · {fit.data.iterations}</p>
      {fit.data.var_a === 0 && <p>The fitted genotype variance is at the zero boundary.</p>}
    </section>}
  </section>
}
