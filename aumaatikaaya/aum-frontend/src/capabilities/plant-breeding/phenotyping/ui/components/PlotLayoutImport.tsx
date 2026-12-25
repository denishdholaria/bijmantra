import { useState } from 'react'
import { useMutation } from '@tanstack/react-query'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/ui/table'
import { readBlobAsText } from '@/shared/lib/blob'
import { plotLayout } from '../../data/fieldMeasurements'

const layoutTemplate = 'plot_name,accession_number,replicate,grid_row,grid_column\n'
const maxLayoutBytes = 128 * 1024

interface PlotLayoutImportProps {
  studyId: string
  trialId: string
  onSaved: (firstPlotId: string) => Promise<void>
}

export function PlotLayoutImport({ studyId, trialId, onSaved }: PlotLayoutImportProps) {
  const [file, setFile] = useState<File | null>(null)
  const preview = useMutation({
    mutationFn: async (source: File) => {
      const csv = await readBlobAsText(source)
      const { plots } = await plotLayout.preview(studyId, { trial_id: trialId, csv })
      return { plots, csv, requestId: crypto.randomUUID() }
    },
  })
  const save = useMutation({
    mutationFn: (review: NonNullable<typeof preview.data>) => plotLayout.import(studyId, {
      trial_id: trialId, csv: review.csv, request_id: review.requestId,
      accession_ids: review.plots.map(plot => plot.accession_id),
    }),
    onSuccess: async ({ plots }) => {
      if (plots[0]) await onSaved(plots[0].id)
    },
  })
  const pending = preview.isPending || save.isPending
  const review = preview.data
  const oversized = file !== null && file.size > maxLayoutBytes
  const error = preview.error ?? save.error

  return (
    <Card>
      <CardHeader><CardTitle>Import Plot Layout</CardTitle></CardHeader>
      <CardContent className="space-y-4">
        <div className="space-y-2">
          <Label htmlFor="plot-layout-csv">Plot layout CSV</Label>
          <Input id="plot-layout-csv" type="file" accept=".csv,text/csv" disabled={pending}
            onChange={event => {
              setFile(event.target.files?.[0] ?? null)
              preview.reset()
              save.reset()
            }} />
          <a className="text-sm text-primary underline" download="plot-layout-template.csv"
            href={`data:text/csv;charset=utf-8,${encodeURIComponent(layoutTemplate)}`}>Download layout template</a>
        </div>
        {oversized && <p role="alert" className="text-destructive">Choose a CSV no larger than 128 KiB.</p>}
        {error && <p role="alert" className="text-destructive">{error.message}</p>}
        <Button type="button" variant="outline" disabled={!file || oversized || pending || save.isSuccess}
          onClick={() => {
            if (file) {
              save.reset()
              preview.mutate(file)
            }
          }}>{preview.isPending ? 'Checking layout…' : 'Preview Layout'}</Button>
        {review && !save.isSuccess && (
          <>
            <div className="max-h-72 overflow-auto">
              <Table aria-label="Plot layout preview">
                <TableHeader><TableRow>
                  <TableHead>Plot</TableHead><TableHead>Accession</TableHead><TableHead>Replicate</TableHead>
                  <TableHead>Row</TableHead><TableHead>Column</TableHead>
                </TableRow></TableHeader>
                <TableBody>{review.plots.map(plot => <TableRow key={plot.plot_name}>
                  <TableCell>{plot.plot_name}</TableCell><TableCell>{plot.accession_number}</TableCell>
                  <TableCell>{plot.replicate}</TableCell><TableCell>{plot.grid_row}</TableCell>
                  <TableCell>{plot.grid_column}</TableCell>
                </TableRow>)}</TableBody>
              </Table>
            </div>
            <Button type="button" disabled={pending} onClick={() => save.mutate(review)}>
              {save.isPending ? 'Importing layout…' : 'Import Layout'}
            </Button>
          </>
        )}
        {save.data && <p role="status">{save.data.plots.length} {save.data.plots.length === 1 ? 'plot' : 'plots'} imported.</p>}
      </CardContent>
    </Card>
  )
}
