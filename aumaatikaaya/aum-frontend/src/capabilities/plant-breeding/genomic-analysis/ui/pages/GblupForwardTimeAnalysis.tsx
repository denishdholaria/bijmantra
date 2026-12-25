import { useEffect, useState } from 'react'
import { useSearchParams } from 'react-router-dom'

import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import {
  getGblupForwardTimeAnalysisRun,
  type GblupForwardTimeAnalysisRun,
  type GblupForwardTimeWindowResult,
} from '../../data/gblup-analysis'

function formatMetric(value: number | null | undefined): string {
  if (value === null || value === undefined || !Number.isFinite(value)) return 'n/a'
  return value.toFixed(4)
}

function WindowCard({ window }: { window: GblupForwardTimeWindowResult }) {
  return (
    <Card>
      <CardHeader>
        <CardTitle>
          Target cycle: {window.target_cycle} (cutoff {window.prediction_cutoff})
        </CardTitle>
      </CardHeader>
      <CardContent className="space-y-3 text-sm">
        <p>Temporal source: {window.temporal_source}</p>
        <p>Status: {window.status}{window.error ? ` — ${window.error}` : ''}</p>
        <p>Training cycles: {window.training_cycles.join(', ') || 'none'}</p>
        <p>
          Historical training genotypes: {window.historical_training_genotypes}; observations:{' '}
          {window.historical_training_observations}
        </p>
        <p>
          Future prediction genotypes: {window.future_prediction_genotypes}; unphenotyped candidates in
          GRM: {window.future_candidate_genotypes}
        </p>
        <p>
          Genotype overlap: previously phenotyped {window.overlap_summary.previously_phenotyped_genotypes}
          {' '}({window.overlap_summary.evaluated_previously_phenotyped} evaluated); unphenotyped
          candidates {window.overlap_summary.unphenotyped_candidate_genotypes}
          {' '}({window.overlap_summary.evaluated_unphenotyped_candidates} evaluated)
        </p>
        {window.status === 'succeeded' && (
          <>
            <p>
              Genomic variance: {formatMetric(window.genomic_variance)}; residual variance:{' '}
              {formatMetric(window.residual_variance)}
            </p>
            <p>
              Pooled predictive ability: {formatMetric(window.metrics?.predictive_ability)}; slope:{' '}
              {formatMetric(window.metrics?.calibration_slope)}; intercept:{' '}
              {formatMetric(window.metrics?.calibration_intercept)}; bias:{' '}
              {formatMetric(window.metrics?.bias)}; RMSE: {formatMetric(window.metrics?.rmse)}; MAE:{' '}
              {formatMetric(window.metrics?.mae)}
            </p>
            <p>
              Previously phenotyped predictive ability:{' '}
              {formatMetric(window.previously_phenotyped_metrics?.predictive_ability)}; RMSE:{' '}
              {formatMetric(window.previously_phenotyped_metrics?.rmse)}
            </p>
            <p>
              Unphenotyped candidates predictive ability:{' '}
              {formatMetric(window.unphenotyped_candidate_metrics?.predictive_ability)}; RMSE:{' '}
              {formatMetric(window.unphenotyped_candidate_metrics?.rmse)}
            </p>
          </>
        )}
      </CardContent>
    </Card>
  )
}

export function GblupForwardTimeAnalysis() {
  const [searchParams] = useSearchParams()
  const runId = searchParams.get('runId')
  const [run, setRun] = useState<GblupForwardTimeAnalysisRun | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [loading, setLoading] = useState(false)

  useEffect(() => {
    if (!runId) return
    let cancelled = false
    setLoading(true)
    setError(null)
    void getGblupForwardTimeAnalysisRun(runId)
      .then((loaded) => {
        if (!cancelled) setRun(loaded)
      })
      .catch((caught) => {
        if (!cancelled) setError(caught instanceof Error ? caught.message : 'Failed to load forward-time run.')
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
          <CardTitle>GBLUP forward-in-time genomic validation</CardTitle>
        </CardHeader>
        <CardContent className="space-y-4">
          {!runId && <p className="text-sm text-muted-foreground">Provide a runId query parameter to load a persisted forward-in-time result.</p>}
          {loading && <p className="text-sm text-muted-foreground">Loading forward-in-time result…</p>}
          {error && (
            <Alert variant="destructive" role="alert">
              <AlertTitle>Analysis not loaded</AlertTitle>
              <AlertDescription>{error}</AlertDescription>
            </Alert>
          )}
          {run?.result && (
            <>
              <p className="text-sm">
                Successful windows: {run.result.successful_windows}; failed windows:{' '}
                {run.result.failed_windows}; pooled predictive ability:{' '}
                {formatMetric(run.result.pooled_metrics?.predictive_ability)}; mean cycle predictive
                ability: {formatMetric(run.result.mean_predictive_ability)}
              </p>
              <div className="space-y-4">
                {run.result.windows.map((window) => (
                  <WindowCard key={`${window.target_cycle}-${window.prediction_cutoff}`} window={window} />
                ))}
              </div>
            </>
          )}
          {run && !run.result && <p className="text-sm text-destructive">No forward-in-time result is available for this run.</p>}
        </CardContent>
      </Card>
    </main>
  )
}

export default GblupForwardTimeAnalysis