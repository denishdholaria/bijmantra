import { z } from 'zod'
import { platformTransport } from '@/platform/auth/transport'

const plotsPath = '/api/v2/phenotyping/observation-units'
const observationsPath = '/api/v2/phenotyping/observations'
const fieldTraitsPath = '/api/v2/phenotyping/field-traits'
const standardVariablesPath = '/api/v2/phenotyping/standard-variables'

export interface Plot {
  id: string
  name: string
  accession_id: string | null
  grid_position?: PlotGridPosition
}

interface PlotGridPosition {
  replicate: number
  grid_row: number
  grid_column: number
}

export interface LayoutPreviewPlot extends PlotGridPosition {
  plot_name: string
  accession_number: string
  accession_id: string
}

interface LayoutReceipt {
  id: string
  plots: Plot[]
  replayed: boolean
}

interface LayoutPayload {
  trial_id: string
  csv: string
}

export interface Measurement {
  id: string
  observation_unit_id: string | null
  field_trait_id: string | null
  revision: number
  trait_name: string | null
  value: string | null
  unit: string | null
}

export interface FieldTrait {
  id: string
  name: string
  unit: string
  variable?: { id: string; name: string; method_name: string; scale_name: string; unit: string }
}

interface StandardVariableDefinition {
  id: string
  name: string
  trait: { id: string; name: string }
  method: { id: string; name: string }
  scale: { id: string; name: string; unit?: string }
}

interface VariableDefinitionInput {
  name: string
  trait_id: string
  method_id: string
  scale_id: string
}

export interface MeasurementInput {
  observation_unit_id: string
  request_id: string
  field_trait_id: string
  value: string
}

export interface CorrectionInput extends MeasurementInput {
  expected_revision: number
  reason: string
}

export type BatchReading = Omit<MeasurementInput, 'request_id'>

export interface FieldBatchSummary {
  id: string
  actor: { subject: string; email: string }
  source?: 'native' | 'brapi'
  recorded_at_ms: number
  reading_count: number
}

export interface FieldBatchReading {
  observation_id: string
  submitted: BatchReading
  original: Measurement | null
  current: Measurement | null
}

function batchPath(studyId: string) {
  return `/api/v2/phenotyping/studies/${encodeURIComponent(studyId)}/measurement-batches`
}

function layoutPath(studyId: string) {
  return `/api/v2/phenotyping/studies/${encodeURIComponent(studyId)}/plot-layouts`
}

export const plotLayout = {
  preview: (studyId: string, input: LayoutPayload) =>
    platformTransport.post<{ plots: LayoutPreviewPlot[] }>(`${layoutPath(studyId)}/preview`, input),
  import: (studyId: string, input: LayoutPayload & { request_id: string; accession_ids: string[] }) =>
    platformTransport.post<LayoutReceipt>(layoutPath(studyId), input),
}

interface Correction {
  before: Measurement
  after: Measurement
  actor: { subject: string; email: string }
  reason: string
  changed_at_ms: number
}

interface MeasurementCreation {
  actor: { subject: string; email: string }
  recorded_at_ms: number
  batch?: { id: string; source: 'native' | 'brapi' }
}

async function list<T>(path: string, filters: URLSearchParams, signal?: AbortSignal): Promise<T[]> {
  const pageSize = 200
  const records: T[] = []
  filters.set('limit', String(pageSize))
  for (let offset = 0; ; offset += pageSize) {
    filters.set('offset', String(offset))
    const page = await platformTransport.get<T[]>(`${path}?${filters}`, { signal })
    records.push(...page)
    if (page.length < pageSize) return records
  }
}

export const fieldMeasurements = {
  standardVariables: (signal: AbortSignal) => list<StandardVariableDefinition>(standardVariablesPath, new URLSearchParams(), signal),
  addStandardVariable: (input: VariableDefinitionInput) => platformTransport.post<StandardVariableDefinition>(standardVariablesPath, input),
  mapFieldTrait: (field: string, variable: string) => platformTransport.post<FieldTrait>(
    `${fieldTraitsPath}/${encodeURIComponent(field)}/variable`, { variable_id: variable },
  ),
  vocabulary: (resource: 'traits' | 'methods' | 'scales', signal: AbortSignal) =>
    list<{ id: string; name: string; unit?: string; data_type?: string }>(`/api/v2/phenotyping/${resource}`, new URLSearchParams(), signal),
  plots: (studyId: string, signal?: AbortSignal) => list<Plot>(
    plotsPath, new URLSearchParams({ study_id: studyId }), signal,
  ),
  observations: (plotId: string, signal?: AbortSignal) => list<Measurement>(
    observationsPath, new URLSearchParams({ observation_unit_id: plotId }), signal,
  ),
  assignPlot: (studyId: string, name: string, accessionId: string) =>
    platformTransport.post<Plot>(plotsPath, { name, study_id: studyId, accession_id: accessionId }),
  record: (input: MeasurementInput) => platformTransport.post<Measurement>(observationsPath, input),
  recordBatch: (study_id: string, request_id: string, rows: BatchReading[]) =>
    platformTransport.post<{ saved: number }>(`${observationsPath}/batch`, { study_id, request_id, rows }),
  batches: (studyId: string, limit: number, offset: number, signal: AbortSignal) =>
    platformTransport.get<FieldBatchSummary[]>(`${batchPath(studyId)}?limit=${limit}&offset=${offset}`, { signal }),
  batchReadings: (studyId: string, id: string, signal: AbortSignal) =>
    platformTransport.get<FieldBatchReading[]>(`${batchPath(studyId)}/${encodeURIComponent(id)}`, { signal }),
  traits: (signal: AbortSignal) => platformTransport.get<FieldTrait[]>(fieldTraitsPath, { signal }),
  addTrait: (input: Pick<FieldTrait, 'name' | 'unit'>) => platformTransport.post<FieldTrait>(fieldTraitsPath, input),
  correct: (id: string, input: CorrectionInput) =>
    platformTransport.post<Measurement>(`${observationsPath}/${encodeURIComponent(id)}/corrections`, input),
  history: (id: string, signal: AbortSignal) =>
    platformTransport.get<Correction[]>(`${observationsPath}/${encodeURIComponent(id)}/corrections`, { signal }),
  creation: (id: string, signal: AbortSignal) =>
    platformTransport.get<MeasurementCreation | null>(`${observationsPath}/${encodeURIComponent(id)}/creation`, { signal }),
}

const count = z.number().int().nonnegative()
const exportReview = z.object({
  id: z.string().uuid(), study_id: z.string().uuid(),
  actor_subject: z.string().min(1), actor_issuer: z.string().min(1),
  recorded_at_ms: count, checked_at_ms: count,
  csv_sha256: z.string().regex(/^[a-f0-9]{64}$/),
  measurement_count: z.number().int().positive(), changed: count, missing: count, added: count,
})

export async function verifyStudyCsv(studyId: string, receiptId: string, file: File) {
  const id = z.string().uuid().parse(receiptId).toLowerCase()
  const bytes = await crypto.subtle.digest('SHA-256', await file.arrayBuffer())
  const hash = Array.from(new Uint8Array(bytes), byte => byte.toString(16).padStart(2, '0')).join('')
  const receipt = exportReview.parse(await platformTransport.get(
    `/api/v2/phenotyping/studies/${encodeURIComponent(studyId)}/measurement-exports/${id}`,
  ))
  if (receipt.study_id !== studyId.toLowerCase() || receipt.id !== id) {
    throw new Error('Unexpected export receipt.')
  }
  return { ...receipt, matches: hash === receipt.csv_sha256 }
}

export async function downloadStudyMeasurements(studyId: string, studyCode: string): Promise<string | null> {
  const { blob, headers } = await platformTransport.getBlobWithHeaders(
    `/api/v2/phenotyping/studies/${encodeURIComponent(studyId)}/measurements.csv`,
    'text/csv',
  )
  if (!blob.size) return null
  const { downloadBlob } = await import('@/shared/lib/spreadsheet')
  const code = studyCode.replace(/[^a-zA-Z0-9_-]+/g, '-').replace(/^-+|-+$/g, '')
  downloadBlob(blob, `study-${code || studyId}-measurements.csv`)
  return headers.get('x-study-export-id') ?? ''
}
