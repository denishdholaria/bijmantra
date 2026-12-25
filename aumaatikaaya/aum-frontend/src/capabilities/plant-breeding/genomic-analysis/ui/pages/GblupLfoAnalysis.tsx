import { useEffect, useState } from 'react'
import { useSearchParams } from 'react-router-dom'

import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { getGblupLfoAnalysisRun, type GblupLfoAnalysisRun } from '../../data/gblup-analysis'

export function GblupLfoAnalysis() {
  const [searchParams] = useSearchParams()
  const runId = searchParams.get('runId')
  const [run, setRun] = useState<GblupLfoAnalysisRun | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [loading, setLoading] = useState(false)

  useEffect(() => {
    if (!runId) return
    let cancelled = false
    setLoading(true)
    setError(null)
    void getGblupLfoAnalysisRun(runId)
      .then((loaded) => {
        if (!cancelled) setRun(loaded)
      })
      .catch((caught) => {
        if (!cancelled) setError(caught instanceof Error ? caught.message : 'Failed to load LFO run.')
      })
      .finally(() => {
        if (!cancelled) setLoading(false)
      })
    return () => {
      cancelled = true
    }
  }, [runId])

  return (
    <main className="container mx-auto space-y-6 p-6">
      <Card>
        <CardHeader>
          <CardTitle>GBLUP Leave-Family-Out genomic validation</CardTitle>
        </CardHeader>
        <CardContent className="space-y-4">
          {!runId && <p className="text-sm text-muted-foreground">Provide a runId query parameter to load a persisted LFO result.</p>}
          {loading && <p className="text-sm text-muted-foreground">Loading LFO result…</p>}
          {error && (
            <Alert variant="destructive" role="alert">
              <AlertTitle>Analysis not loaded</AlertTitle>
              <AlertDescription>{error}</AlertDescription>
            </Alert>
          )}
          {run?.result && (
            <p className="text-sm">
              Successful families: {run.result.successful_families}; pooled predictive ability:{' '}
              {run.result.pooled_metrics?.predictive_ability ?? 'n/a'}
            </p>
          )}
          {run && !run.result && <p className="text-sm text-destructive">No LFO result is available for this run.</p>}
        </CardContent>
      </Card>
    </main>
  )
}

export default GblupLfoAnalysis