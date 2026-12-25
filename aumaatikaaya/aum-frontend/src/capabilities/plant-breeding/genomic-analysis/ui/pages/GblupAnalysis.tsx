import { useEffect, useState } from 'react'
import { useSearchParams } from 'react-router-dom'

import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { getGblupAnalysisRun, type GblupAnalysisRun } from '../../data/gblup-analysis'
import { GblupResultView } from '../components/GblupResultView'

export function GblupAnalysis() {
  const [searchParams] = useSearchParams()
  const runId = searchParams.get('runId')
  const [run, setRun] = useState<GblupAnalysisRun | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [loading, setLoading] = useState(false)

  useEffect(() => {
    if (!runId) return
    let cancelled = false
    setLoading(true)
    setError(null)
    void getGblupAnalysisRun(runId)
      .then((loaded) => {
        if (!cancelled) setRun(loaded)
      })
      .catch((caught) => {
        if (!cancelled) setError(caught instanceof Error ? caught.message : 'Failed to load GBLUP run.')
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
          <CardTitle>GBLUP prediction and reliability</CardTitle>
        </CardHeader>
        <CardContent className="space-y-4">
          {!runId && <p className="text-sm text-muted-foreground">Provide a runId query parameter to load a persisted GBLUP result.</p>}
          {loading && <p className="text-sm text-muted-foreground">Loading GBLUP result…</p>}
          {error && (
            <Alert variant="destructive" role="alert">
              <AlertTitle>Analysis not loaded</AlertTitle>
              <AlertDescription>{error}</AlertDescription>
            </Alert>
          )}
          {run?.result && <GblupResultView result={run.result} />}
          {run && !run.result && <p className="text-sm text-destructive">No GBLUP result is available for this run.</p>}
        </CardContent>
      </Card>
    </main>
  )
}

export default GblupAnalysis
