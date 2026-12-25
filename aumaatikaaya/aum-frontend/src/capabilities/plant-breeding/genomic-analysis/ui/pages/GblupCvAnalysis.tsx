import { useEffect, useState } from 'react'
import { useSearchParams } from 'react-router-dom'

import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { getGblupCvAnalysisRun, type GblupCvAnalysisRun } from '../../data/gblup-analysis'
import { GblupCvResultView } from '../components/GblupCvResultView'

export function GblupCvAnalysis() {
  const [searchParams] = useSearchParams()
  const runId = searchParams.get('runId')
  const [run, setRun] = useState<GblupCvAnalysisRun | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [loading, setLoading] = useState(false)

  useEffect(() => {
    if (!runId) return
    let cancelled = false
    setLoading(true)
    setError(null)
    void getGblupCvAnalysisRun(runId)
      .then((loaded) => {
        if (!cancelled) setRun(loaded)
      })
      .catch((caught) => {
        if (!cancelled) setError(caught instanceof Error ? caught.message : 'Failed to load cross-validation run.')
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
          <CardTitle>GBLUP CV1 empirical genomic cross-validation</CardTitle>
        </CardHeader>
        <CardContent className="space-y-4">
          {!runId && <p className="text-sm text-muted-foreground">Provide a runId query parameter to load a persisted cross-validation result.</p>}
          {loading && <p className="text-sm text-muted-foreground">Loading cross-validation result…</p>}
          {error && (
            <Alert variant="destructive" role="alert">
              <AlertTitle>Analysis not loaded</AlertTitle>
              <AlertDescription>{error}</AlertDescription>
            </Alert>
          )}
          {run?.result && <GblupCvResultView result={run.result} />}
          {run && !run.result && <p className="text-sm text-destructive">No cross-validation result is available for this run.</p>}
        </CardContent>
      </Card>
    </main>
  )
}

export default GblupCvAnalysis