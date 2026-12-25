import { useRef, useState, type FormEvent } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Link, useSearchParams } from 'react-router-dom'
import { toast } from 'sonner'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { accessionCatalogKey, accessionCatalogReader } from '@/capabilities/seed-bank'
import { useAuthStore } from '@/platform/auth/auth'
import { downloadStudyMeasurements, fieldMeasurements, type FieldTrait } from '../../data/fieldMeasurements'
import { MeasurementCorrection } from './MeasurementCorrection'
import { FieldMeasurementBatch } from './FieldMeasurementBatch'
import { FieldBatchHistory } from './FieldBatchHistory'
import { PlotLayoutImport } from './PlotLayoutImport'
import { StandardVariableEditor } from './StandardVariableEditor'
import { StudyPlotEvents } from './StudyPlotEvents'
import { StudyCsvReview } from './StudyCsvReview'
import { StudyPlotImages } from './StudyPlotImages'

const selectClass = 'h-10 w-full rounded-md border border-input bg-background px-3'
const accessionPageSize = 50

interface StudyMeasurementsProps {
  studyId: string
  studyCode: string
  trialId: string
}

export function StudyMeasurements({ studyId, studyCode, trialId }: StudyMeasurementsProps) {
  const queryClient = useQueryClient()
  const canCorrect = useAuthStore(state => state.user?.permissions?.includes(`phenotyping:study:${studyId}:correct`) ?? false)
  const [params, setParams] = useSearchParams()
  const [search, setSearch] = useState('')
  const [accessionPage, setAccessionPage] = useState(0)
  const [accessionId, setAccessionId] = useState('')
  const [plotName, setPlotName] = useState('')
  const [traitId, setTraitId] = useState('')
  const [addingTrait, setAddingTrait] = useState(false)
  const pendingRequest = useRef<{ key: string; id: string } | null>(null)
  const catalog = useQuery({
    queryKey: [...accessionCatalogKey, 'study-picker', search, accessionPage],
    queryFn: () => accessionCatalogReader.list(search, accessionPageSize, accessionPage * accessionPageSize),
  })
  const plotKey = ['field-plots', studyId]
  const plots = useQuery({
    queryKey: plotKey,
    queryFn: ({ signal }) => fieldMeasurements.plots(studyId, signal),
  })
  const assigned = plots.data?.filter(plot => plot.accession_id) ?? []
  const plot = assigned.find(option => option.id === params.get('plot')) ?? assigned[0]
  const plotId = plot?.id ?? ''
  const plottedAccession = plot?.accession_id ?? ''
  const accession = useQuery({
    queryKey: [...accessionCatalogKey, 'detail', plottedAccession],
    queryFn: () => accessionCatalogReader.get(plottedAccession),
    enabled: !!plottedAccession,
  })
  const observations = useQuery({
    queryKey: ['field-observations', plotId],
    queryFn: ({ signal }) => fieldMeasurements.observations(plotId, signal),
    enabled: !!plotId,
  })

  const traitKey = ['field-traits']
  const traits = useQuery({
    queryKey: traitKey,
    queryFn: ({ signal }) => fieldMeasurements.traits(signal),
  })
  const selectedTrait = traits.data?.find(trait => trait.id === traitId)
  const addTrait = useMutation({
    mutationFn: fieldMeasurements.addTrait,
    onSuccess: saved => {
      queryClient.setQueryData<FieldTrait[]>(traitKey, current => current?.some(trait => trait.id === saved.id)
        ? current : [...(current ?? []), saved])
      void queryClient.invalidateQueries({ queryKey: traitKey })
      setTraitId(saved.id)
      setAddingTrait(false)
    },
  })

  function selectPlot(id: string) {
    setParams(current => {
      const next = new URLSearchParams(current)
      next.set('plot', id)
      return next
    }, { replace: true })
  }

  function changeAccessionPage(page: number) {
    setAccessionPage(page)
    setAccessionId('')
  }

  const assign = useMutation({
    mutationFn: () => fieldMeasurements.assignPlot(studyId, plotName.trim(), accessionId),
    onSuccess: async saved => {
      setPlotName('')
      setAccessionId('')
      await queryClient.invalidateQueries({ queryKey: plotKey })
      selectPlot(saved.id)
    },
  })
  const record = useMutation({
    mutationFn: fieldMeasurements.record,
    onSuccess: (_, input) => queryClient.invalidateQueries({ queryKey: ['field-observations', input.observation_unit_id] }),
  })
  const exportCsv = useMutation({
    mutationFn: () => downloadStudyMeasurements(studyId, studyCode),
    onSuccess: downloaded => {
      if (downloaded === null) toast.info('There are no saved measurements in this study.')
      if (downloaded === '') toast.warning('No receipt ID was returned for this file.')
    },
  })

  function saveMeasurement(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (!plotId || !selectedTrait || record.isPending) return
    const form = event.currentTarget
    const data = new FormData(form)
    const valueInput = form.elements.namedItem('value')
    const value = String(data.get('value') ?? '').trim()
    if (!value) return
    const payload = { observation_unit_id: plotId, field_trait_id: selectedTrait.id, value }
    const key = JSON.stringify(payload)
    if (pendingRequest.current?.key !== key) pendingRequest.current = { key, id: crypto.randomUUID() }
    record.mutate({ ...payload, request_id: pendingRequest.current.id }, {
      onSuccess: () => {
        if (valueInput instanceof HTMLInputElement) valueInput.value = ''
        pendingRequest.current = null
      },
    })
  }

  return <div className="space-y-5">
    <Card>
      <CardHeader><CardTitle>Assign an Accession to a Plot</CardTitle></CardHeader>
      <CardContent>
        <form className="space-y-3" onSubmit={event => {
          event.preventDefault()
          if (plotName.trim() && accessionId && !assign.isPending) assign.mutate()
        }}>
          <div><Label htmlFor="plot-name">Plot Name</Label><Input id="plot-name" value={plotName} onChange={event => setPlotName(event.target.value)} required /></div>
          <div><Label htmlFor="plot-accession-search">Search Seed Bank Accessions</Label><Input id="plot-accession-search" value={search} onChange={event => {
            setSearch(event.target.value)
            changeAccessionPage(0)
          }} placeholder="Accession number or name" /></div>
          <div>
            <Label htmlFor="plot-accession">Accession</Label>
            <select id="plot-accession" required value={accessionId} onChange={event => setAccessionId(event.target.value)} className={selectClass}>
              <option value="">Select an active accession</option>
              {catalog.data?.data.filter(item => item.lifecycle_status === 'active').map(item => <option key={item.id} value={item.id}>{item.number}{item.name ? ` — ${item.name}` : ''}</option>)}
            </select>
            {catalog.isError && <p role="alert">Unable to load accessions.</p>}
            {(accessionPage > 0 || (catalog.data?.pagination.total ?? 0) > accessionPageSize) && <div className="mt-2 flex items-center gap-2">
              <Button type="button" variant="outline" size="sm" disabled={accessionPage === 0} onClick={() => changeAccessionPage(accessionPage - 1)}>Previous</Button>
              <span className="text-sm">Page {accessionPage + 1}</span>
              <Button type="button" variant="outline" size="sm" disabled={(accessionPage + 1) * accessionPageSize >= (catalog.data?.pagination.total ?? 0)} onClick={() => changeAccessionPage(accessionPage + 1)}>Next</Button>
            </div>}
          </div>
          {assign.isError && <p role="alert" className="text-destructive">{assign.error.message}</p>}
          <Button type="submit" disabled={!accessionId || !plotName.trim() || assign.isPending}>Assign Plot</Button>
        </form>
      </CardContent>
    </Card>

    <PlotLayoutImport studyId={studyId} trialId={trialId} onSaved={async id => {
      await queryClient.invalidateQueries({ queryKey: plotKey })
      selectPlot(id)
    }} />

    <Card>
      <CardHeader className="flex flex-wrap items-center justify-between gap-3">
        <CardTitle>Record a Measurement</CardTitle>
        <Button type="button" variant="outline" disabled={!assigned.length || exportCsv.isPending || record.isPending} onClick={() => exportCsv.mutate()}>
          {exportCsv.isPending ? 'Preparing CSV…' : 'Export Study CSV'}
        </Button>
      </CardHeader>
      <CardContent className="space-y-4">
        <StudyCsvReview key={`export:${studyId}:${exportCsv.data ?? ''}`} studyId={studyId} receiptId={exportCsv.data ?? ''} />
        {exportCsv.isError && <p role="alert" className="text-destructive">Unable to export the study measurements. Try again.</p>}
        <div className="space-y-3">
          <Button type="button" size="sm" variant="outline" aria-expanded={addingTrait} onClick={() => setAddingTrait(!addingTrait)}>
            {addingTrait ? 'Close Trait Form' : 'Add Trait and Unit'}
          </Button>
          {addingTrait && <form className="space-y-3 rounded-md border p-3" onSubmit={event => {
            event.preventDefault()
            const data = new FormData(event.currentTarget)
            const name = String(data.get('name') ?? '').trim()
            const unit = String(data.get('unit') ?? '').trim()
            if (name && unit && !addTrait.isPending) addTrait.mutate({ name, unit })
          }}>
            <div><Label htmlFor="new-measurement-trait">Trait Name</Label><Input id="new-measurement-trait" name="name" maxLength={128} required /></div>
            <div><Label htmlFor="new-measurement-unit">Standard Unit</Label><Input id="new-measurement-unit" name="unit" maxLength={32} required /></div>
            {addTrait.isError && <p role="alert" className="text-destructive">{addTrait.error.message}</p>}
            <Button type="submit" disabled={addTrait.isPending}>Save Trait</Button>
          </form>}
          {traits.isError && <p role="alert">Unable to load the trait library.</p>}
        </div>
        <StandardVariableEditor traits={traits.data ?? []} />
        {assigned.length > 0 && !!traits.data?.length && <FieldMeasurementBatch key={studyId} studyId={studyId} plots={assigned} traits={traits.data} />}
        {plots.isPending && <p role="status">Loading plots…</p>}
        {plots.isError && <p role="alert">Unable to load plots.</p>}
        {plots.isSuccess && !plot && <p>Assign an accession to a plot to begin.</p>}
        {plot && <>
          <div>
            <Label htmlFor="measurement-plot">Plot</Label>
            <select id="measurement-plot" disabled={record.isPending} value={plotId} onChange={event => selectPlot(event.target.value)} className={selectClass}>
              {assigned.map(item => <option key={item.id} value={item.id}>{item.name}</option>)}
            </select>
            {accession.data && <Link className="text-sm underline" to={`/seed-bank/accessions/${accession.data.id}`}>{accession.data.number}{accession.data.name ? ` — ${accession.data.name}` : ''}</Link>}
            {plot.grid_position && <p className="text-sm text-muted-foreground">
              Replicate {plot.grid_position.replicate}, row {plot.grid_position.grid_row}, column {plot.grid_position.grid_column}
            </p>}
          </div>
          <form key={plotId} onSubmit={saveMeasurement} className="space-y-3">
            <div>
              <Label htmlFor="measurement-trait">Trait</Label>
              <select id="measurement-trait" className={selectClass} value={traitId} onChange={event => setTraitId(event.target.value)} required>
                <option value="">Select a trait and unit</option>
                {traits.data?.map(trait => <option key={trait.id} value={trait.id}>{trait.name} ({trait.unit})</option>)}
              </select>
            </div>
            {selectedTrait?.variable && <dl className="text-sm text-muted-foreground">
              <dt>Observation variable</dt><dd>{selectedTrait.variable.name}</dd>
              <dt>Method</dt><dd>{selectedTrait.variable.method_name}</dd>
              <dt>Scale</dt><dd>{selectedTrait.variable.scale_name} ({selectedTrait.variable.unit})</dd>
            </dl>}
            {selectedTrait && !selectedTrait.variable && <p className="text-sm text-muted-foreground">This trait is unmapped. Link a standard variable above to tag new readings.</p>}
            <div><Label htmlFor="measurement-value">Value{selectedTrait ? ` (${selectedTrait.unit})` : ''}</Label><Input id="measurement-value" name="value" type="number" step="any" required /></div>
            {record.isError && <p role="alert" className="text-destructive">{record.error.message}</p>}
            <Button type="submit" disabled={record.isPending || !selectedTrait}>Save Measurement</Button>
          </form>
          <div>
            <h3 className="font-semibold">Saved Measurements</h3>
            {observations.isPending && <p role="status">Loading measurements…</p>}
            {observations.isError && <p role="alert">Unable to load measurements.</p>}
            {observations.isSuccess && observations.data.length === 0 && <p>No measurements yet.</p>}
            <ul className="space-y-1">
              {observations.data?.map(item => <li key={item.id}>
                <MeasurementCorrection measurement={item} plots={assigned} traits={traits.data ?? []} canCorrect={canCorrect} onSaved={saved => {
                  void queryClient.invalidateQueries({ queryKey: ['field-observations'] })
                  void queryClient.invalidateQueries({ queryKey: ['field-batch', studyId] })
                  if (saved.observation_unit_id && saved.observation_unit_id !== plotId) selectPlot(saved.observation_unit_id)
                  toast.success('Measurement corrected.')
                }} />
              </li>)}
            </ul>
          </div>
        </>}
      </CardContent>
    </Card>
    <FieldBatchHistory key={studyId} studyId={studyId} plots={assigned} traits={traits.data ?? []} />
    {plot && <StudyPlotEvents key={`${studyId}:${plot.id}`} studyId={studyId} plot={plot} />}
    {plot && <StudyPlotImages key={`images:${studyId}:${plot.id}`} studyId={studyId} plot={plot} />}
  </div>
}
