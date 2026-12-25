import { authBearerHeader } from '@/platform/auth/current-token'

export interface GrmInput {
  individual_ids: string[]
  marker_ids: string[]
  genotypes: number[][]
}

export interface GrmResult {
  individual_ids: string[]
  marker_ids: string[]
  individual_count: number
  marker_count: number
  matrix: number[][]
}

export interface AnalysisRunEvent {
  id: string
  actor_subject: string
  event_type: 'submitted' | 'succeeded' | 'failed'
  details: Record<string, unknown>
  created_at: number
}

export interface GrmAnalysisRun {
  id: string
  method_id: string
  method_version: string
  implementation_version: string
  input_sha256: string | null
  status: 'running' | 'succeeded' | 'failed'
  input: GrmInput
  result: GrmResult | null
  error: string | null
  submitted_at: number
  completed_at: number | null
  events: AnalysisRunEvent[]
}

export interface ParsedGrmTsv {
  input: GrmInput
  individualCount: number
  markerCount: number
}

export class GrmAnalysisError extends Error {
  constructor(
    message: string,
    readonly status: number,
    readonly runId?: string,
  ) {
    super(message)
    this.name = 'GrmAnalysisError'
  }
}

const MAX_INDIVIDUALS = 200
const MAX_MARKERS = 50_000
const MAX_DOSAGES = 250_000

/**
 * Parse a strict tab-separated dosage table. The first header is
 * `individual_id`; remaining headers are unique marker IDs. Each data row is
 * one individual in the same marker order. Empty fields/rows and non-decimal,
 * non-finite, or out-of-range dosages are rejected rather than coerced.
 */
export function parseGrmTsv(text: string): ParsedGrmTsv {
  const normalized = text.replace(/\r\n?/g, '\n').replace(/\n+$/, '')
  if (!normalized) throw new Error('Add a tab-separated genotype table first.')

  const lines = normalized.split('\n')
  if (lines.some((line) => line.length === 0)) {
    throw new Error('Blank rows are not allowed in the genotype table.')
  }
  const header = lines[0].split('\t')
  if (header[0] !== 'individual_id') {
    throw new Error('The first header must be exactly `individual_id`.')
  }
  const markerIds = header.slice(1)
  if (markerIds.length === 0 || markerIds.length > MAX_MARKERS) {
    throw new Error(`Provide between 1 and ${MAX_MARKERS.toLocaleString()} marker columns.`)
  }
  validateIdentifiers(markerIds, 'Marker')

  const dataLines = lines.slice(1)
  if (dataLines.length < 2 || dataLines.length > MAX_INDIVIDUALS) {
    throw new Error(`Provide between 2 and ${MAX_INDIVIDUALS} individual rows.`)
  }
  if (dataLines.length * markerIds.length > MAX_DOSAGES) {
    throw new Error('The genotype table exceeds the synchronous dosage limit.')
  }

  const individualIds: string[] = []
  const genotypes: number[][] = []
  for (let rowIndex = 0; rowIndex < dataLines.length; rowIndex += 1) {
    const cells = dataLines[rowIndex].split('\t')
    if (cells.length !== markerIds.length + 1) {
      throw new Error(`Row ${rowIndex + 2} must contain one individual ID and ${markerIds.length} dosages.`)
    }
    const individualId = cells[0]
    individualIds.push(individualId)
    const row = cells.slice(1).map((cell, columnIndex) => {
      if (!/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?$/.test(cell)) {
        throw new Error(`Row ${rowIndex + 2}, marker ${markerIds[columnIndex]} is not a numeric dosage.`)
      }
      const dosage = Number(cell)
      if (!Number.isFinite(dosage) || dosage < 0 || dosage > 2) {
        throw new Error(`Dosage at row ${rowIndex + 2}, marker ${markerIds[columnIndex]} must be in [0, 2].`)
      }
      return dosage
    })
    genotypes.push(row)
  }
  validateIdentifiers(individualIds, 'Individual')

  return {
    input: { individual_ids: individualIds, marker_ids: markerIds, genotypes },
    individualCount: individualIds.length,
    markerCount: markerIds.length,
  }
}

function validateIdentifiers(values: string[], label: string): void {
  if (values.some((value) => value.length === 0 || value.trim() !== value)) {
    throw new Error(`${label} IDs must be non-empty and have no surrounding whitespace.`)
  }
  if (new Set(values).size !== values.length) {
    throw new Error(`${label} IDs must be unique.`)
  }
}

async function request<T>(url: string, init?: RequestInit): Promise<T> {
  const headers = new Headers(init?.headers)
  headers.set('accept', 'application/json')
  if (init?.body) headers.set('content-type', 'application/json')
  const authorization = authBearerHeader()
  if (authorization) headers.set('authorization', authorization)

  const response = await fetch(url, { ...init, headers })
  if (!response.ok) {
    const body = (await response.json().catch(() => null)) as
      | { error?: string; run_id?: string }
      | null
    throw new GrmAnalysisError(
      body?.error ?? `Analysis request failed (HTTP ${response.status}).`,
      response.status,
      body?.run_id,
    )
  }
  return (await response.json()) as T
}

export async function getGrmAnalysisRun(runId: string): Promise<GrmAnalysisRun> {
  return request<GrmAnalysisRun>(`/api/v2/compute/runs/${encodeURIComponent(runId)}`)
}

/** Submit, then retrieve the stored run so the caller sees persisted state. */
export async function submitGrmAnalysis(input: GrmInput): Promise<GrmAnalysisRun> {
  const submitted = await request<GrmAnalysisRun>('/api/v2/compute/grm', {
    method: 'POST',
    body: JSON.stringify(input),
  })
  return getGrmAnalysisRun(submitted.id)
}
