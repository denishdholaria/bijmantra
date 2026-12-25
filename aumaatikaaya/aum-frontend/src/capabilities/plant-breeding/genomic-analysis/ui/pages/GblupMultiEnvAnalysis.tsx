import { useEffect, useState } from 'react'
import { useSearchParams } from 'react-router-dom'

import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { Button } from '@/components/ui/button'
import { Textarea } from '@/components/ui/textarea'
import {
  getMultiEnvGblupAnalysisRun,
  submitMultiEnvGblupAnalysis,
  type MultiEnvGblupAnalysisRun,
  type MultiEnvGblupInput,
} from '../../data/gblup-analysis'
import { MultiEnvGblupResultView } from '../components/MultiEnvGblupResultView'

export function GblupMultiEnvAnalysis() {
  const [searchParams] = useSearchParams()
  const runId = searchParams.get('runId')
  const [run, setRun] = useState<MultiEnvGblupAnalysisRun | null>(null)
  const [payload, setPayload] = useState('')
  const [error, setError] = useState<string | null>(null)
  const [loading, setLoading] = useState(false)

  useEffect(() => {
    if (!runId) return
    let cancelled = false
    setLoading(true)
    setError(null)
    void getMultiEnvGblupAnalysisRun(runId)
      .then((loaded) => {
        if (!cancelled) setRun(loaded)
      })
      .catch((caught) => {
        if (!cancelled) setError(caught instanceof Error ? caught.message : 'Failed to load run.')
      })
      .finally(() => {
        if (!cancelled) setLoading(false)
      })
    return () => {
      cancelled = true
    }
  }, [runId])

  async function handleSubmit() {
    setLoading(true)
    setError(null)
    try {
      const input = JSON.parse(payload) as MultiEnvGblupInput
      const submitted = await submitMultiEnvGblupAnalysis(input)
      setRun(submitted)
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Submission failed')
    } finally {
      setLoading(false)
    }
  }

  return (
    <main className="container mx-auto space-y-6 p-6">
      <Card>
        <CardHeader>
          <CardTitle>Multi-environment GBLUP</CardTitle>
        </CardHeader>
        <CardContent className="space-y-4">
          {!runId && (
            <>
              <Textarea
                value={payload}
                onChange={(event) => setPayload(event.target.value)}
                placeholder="Paste a multi-environment GBLUP request JSON payload"
                rows={10}
              />
              <Button onClick={handleSubmit} disabled={loading || payload.trim().length === 0}>
                {loading ? 'Submitting...' : 'Submit analysis'}
              </Button>
            </>
          )}
          {loading && <p className="text-sm text-muted-foreground">Loading...</p>}
          {error && (
            <Alert variant="destructive" role="alert">
              <AlertTitle>Analysis not loaded</AlertTitle>
              <AlertDescription>{error}</AlertDescription>
            </Alert>
          )}
          {run?.result && <MultiEnvGblupResultView result={run.result} />}
          {run && !run.result && <p className="text-sm text-destructive">No result is available for this run.</p>}
        </CardContent>
      </Card>
    </main>
  )
}

export default GblupMultiEnvAnalysis