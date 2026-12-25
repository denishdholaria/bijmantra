import { useState } from 'react'
import { AlertCircle, Calculator, Download, FileUp, FlaskConical } from 'lucide-react'

import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { Label } from '@/components/ui/label'
import { Textarea } from '@/components/ui/textarea'
import {
  getGrmAnalysisRun,
  GrmAnalysisError,
  parseGrmTsv,
  submitGrmAnalysis,
  type GrmAnalysisRun,
} from '@/capabilities/plant-breeding/genomic-analysis/data/grm-analysis'

const FORMAT_EXAMPLE = `individual_id\tmarker_1\tmarker_2
line_001\t0\t1
line_002\t1\t2
line_003\t2\t0`

function downloadResult(run: GrmAnalysisRun): void {
  if (!run.result) return
  const { individual_ids: ids, matrix } = run.result
  const csv = [
    ['individual_id', ...ids].join(','),
    ...ids.map((id, index) => [id, ...matrix[index].map((value) => String(value))].join(',')),
  ].join('\n')
  const url = URL.createObjectURL(new Blob([csv], { type: 'text/csv;charset=utf-8' }))
  const anchor = document.createElement('a')
  anchor.href = url
  anchor.download = `grm-${run.id}.csv`
  anchor.click()
  URL.revokeObjectURL(url)
}

function WasmGBLUP() {
  const [table, setTable] = useState('')
  const [run, setRun] = useState<GrmAnalysisRun | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [loading, setLoading] = useState(false)

  async function onFileSelected(file?: File): Promise<void> {
    if (!file) return
    setError(null)
    try {
      setTable(await file.text())
      setRun(null)
    } catch {
      setError('The selected file could not be read.')
    }
  }

  async function runAnalysis(): Promise<void> {
    setLoading(true)
    setError(null)
    setRun(null)
    try {
      const submittedInput = parseGrmTsv(table).input
      const persistedRun = await submitGrmAnalysis(submittedInput)
      setRun(persistedRun)
    } catch (caught) {
      if (caught instanceof GrmAnalysisError && caught.runId) {
        try {
          setRun(await getGrmAnalysisRun(caught.runId))
        } catch {
          // Keep the original scientific/API error visible if run retrieval fails.
        }
      }
      setError(caught instanceof Error ? caught.message : 'The GRM analysis failed.')
    } finally {
      setLoading(false)
    }
  }

  const result = run?.result

  return (
    <main className="container mx-auto space-y-6 p-6">
      <header className="space-y-2">
        <div className="flex items-center gap-3">
          <Calculator aria-hidden="true" className="h-8 w-8 text-primary" />
          <div>
            <h1 className="text-3xl font-bold">Genomic Relationship Matrix</h1>
            <p className="text-muted-foreground">VanRaden method 1 — server-computed and tenant-scoped</p>
          </div>
        </div>
        <Badge variant="secondary">Supported method: GRM VanRaden 1</Badge>
      </header>

      <Alert>
        <FlaskConical className="h-4 w-4" />
        <AlertTitle>Input and method limits</AlertTitle>
        <AlertDescription>
          Import individual-major allele dosages from 0 to 2. Missing values and all-monomorphic datasets are rejected.
          This workflow computes a GRM only; GBLUP is not yet available through the active backend.
        </AlertDescription>
      </Alert>

      {error && (
        <Alert variant="destructive" role="alert">
          <AlertCircle className="h-4 w-4" />
          <AlertTitle>Analysis not completed</AlertTitle>
          <AlertDescription>{error}</AlertDescription>
          {run?.status === 'failed' && <p className="mt-2 text-xs">Failed run retained: {run.id}</p>}
        </Alert>
      )}

      <div className="grid gap-6 lg:grid-cols-[minmax(0,1fr)_minmax(0,1.4fr)]">
        <Card>
          <CardHeader>
            <CardTitle>Genotype dosage table</CardTitle>
            <CardDescription>
              TSV format: first header `individual_id`, followed by unique marker IDs; each row contains one unique
              individual ID and one finite dosage per marker. Up to 200 individuals and 250,000 dosages.
            </CardDescription>
          </CardHeader>
          <CardContent className="space-y-4">
            <div className="space-y-2">
              <Label htmlFor="grm-file">Import a tab-separated file</Label>
              <input
                id="grm-file"
                type="file"
                accept=".tsv,.txt,text/tab-separated-values,text/plain"
                aria-label="Import genotype dosage TSV"
                className="block w-full text-sm file:mr-3 file:rounded-md file:border-0 file:bg-secondary file:px-3 file:py-2 file:font-medium"
                onChange={(event) => void onFileSelected(event.currentTarget.files?.[0])}
              />
            </div>
            <div className="space-y-2">
              <Label htmlFor="grm-table">Or paste TSV data</Label>
              <Textarea
                id="grm-table"
                value={table}
                onChange={(event) => {
                  setTable(event.target.value)
                  setRun(null)
                  setError(null)
                }}
                placeholder={FORMAT_EXAMPLE}
                className="min-h-64 font-mono text-xs"
                spellCheck={false}
                aria-describedby="grm-table-help"
              />
              <p id="grm-table-help" className="text-xs text-muted-foreground">
                No imputation or marker filtering is performed. Keep each ID and marker column aligned with the source dataset.
              </p>
            </div>
            <Button onClick={() => void runAnalysis()} disabled={loading || table.length === 0} className="w-full">
              {loading ? 'Submitting and retrieving result…' : 'Run and save GRM analysis'}
            </Button>
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <div className="flex flex-wrap items-start justify-between gap-3">
              <div>
                <CardTitle>Persisted analysis result</CardTitle>
                <CardDescription>
                  {run ? `Run ${run.id} · ${run.method_id} v${run.method_version}` : 'No analysis run loaded.'}
                </CardDescription>
              </div>
              <Button variant="outline" size="sm" onClick={() => run && downloadResult(run)} disabled={!result}>
                <Download aria-hidden="true" className="mr-2 h-4 w-4" />
                Export CSV
              </Button>
            </div>
          </CardHeader>
          <CardContent className="space-y-4">
            {run && (
              <div className="flex flex-wrap gap-2 text-sm">
                <Badge variant={run.status === 'succeeded' ? 'default' : 'destructive'}>{run.status}</Badge>
                {result && <Badge variant="outline">{result.individual_count} individuals × {result.marker_count} markers</Badge>}
                <Badge variant="outline">{run.implementation_version}</Badge>
                <Badge variant="outline">{run.events.length} provenance events</Badge>
              </div>
            )}
            {run?.input_sha256 && (
              <p className="break-all font-mono text-xs text-muted-foreground">
                Submitted JSON SHA-256 (not source TSV bytes): {run.input_sha256}
              </p>
            )}
            {result ? (
              <div className="max-h-[32rem] overflow-auto rounded-md border">
                <table className="w-full border-collapse text-sm">
                  <caption className="sr-only">VanRaden 1 genomic relationship matrix</caption>
                  <thead className="sticky top-0 bg-background">
                    <tr>
                      <th scope="col" className="sticky left-0 border-b bg-background p-2 text-left">Individual</th>
                      {result.individual_ids.map((id) => (
                        <th scope="col" key={id} className="border-b p-2 text-right font-mono">{id}</th>
                      ))}
                    </tr>
                  </thead>
                  <tbody>
                    {result.individual_ids.map((id, rowIndex) => (
                      <tr key={id}>
                        <th scope="row" className="sticky left-0 border-b bg-background p-2 text-left font-mono">{id}</th>
                        {result.matrix[rowIndex].map((value, columnIndex) => (
                          <td key={result.individual_ids[columnIndex]} className="border-b p-2 text-right tabular-nums">
                            {value.toFixed(6)}
                          </td>
                        ))}
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            ) : run?.status === 'failed' ? (
              <p className="text-sm text-destructive">The run was retained as failed; no result matrix was fabricated.</p>
            ) : (
              <div className="flex min-h-64 items-center justify-center rounded-md border border-dashed text-center text-sm text-muted-foreground">
                Import a dosage table and run the supported analysis to see its stored result.
              </div>
            )}
          </CardContent>
        </Card>
      </div>
    </main>
  )
}

export default WasmGBLUP
export { WasmGBLUP }
