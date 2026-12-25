import { platformTransport } from '@/platform/auth/transport'
import type { Plate } from '@/types/generated/Plate'

const path = '/api/v2/genotyping/plates'

export interface PlateRegistration {
  name: string
  plate_format: string
  plate_barcode: string
  sample_type: string
}

export const plateRegistryKey = ['plate-registry'] as const

export interface WellAssignment {
  well: string
  revision: number
  sample_id: string
  accession_id: string
  assigned_by: { subject: string; email: string }
  assigned_at_ms: number
}

export interface PlateMapPreview {
  ready: boolean
  rows: {
    line: number
    well: string
    sample_id: string | null
    sample_name: string | null
    accession_id: string | null
    errors: string[]
  }[]
}

export interface WellCorrectionInput {
  request_id: string
  expected_revision: number
  sample_id: string
  reason: string
}

export interface WellCorrection {
  previous_sample_id: string
  previous_accession_id: string
  assignment: WellAssignment
  reason: string
}

interface WellHistory {
  original: WellAssignment
  corrections: WellCorrection[]
}

const wellsPath = (id: string) => `${path}/${encodeURIComponent(id)}/wells`
const revisionsPath = (id: string, well: string) => `${wellsPath(id)}/${encodeURIComponent(well)}/revisions`
const importsPath = (id: string) => `${path}/${encodeURIComponent(id)}/well-imports`

export const plateRegistry = {
  list: (search: string, limit: number, offset: number, signal: AbortSignal) => {
    const params = new URLSearchParams({ search, limit: String(limit), offset: String(offset) })
    return platformTransport.get<Plate[]>(`${path}?${params}`, { signal })
  },
  register: (plate: PlateRegistration, request_id: string) =>
    platformTransport.post<Plate>(path, { ...plate, request_id }),
  wells: (id: string, signal: AbortSignal) =>
    platformTransport.get<WellAssignment[]>(wellsPath(id), { signal }),
  assign: (id: string, well: string, sample_id: string, request_id: string) =>
    platformTransport.post<WellAssignment>(wellsPath(id), { well, sample_id, request_id }),
  history: (id: string, well: string, signal: AbortSignal) =>
    platformTransport.get<WellHistory>(revisionsPath(id, well), { signal }),
  correct: (id: string, well: string, input: WellCorrectionInput) =>
    platformTransport.post<WellCorrection>(revisionsPath(id, well), input),
  previewMap: (id: string, csv: string) =>
    platformTransport.post<PlateMapPreview>(`${importsPath(id)}/preview`, { csv }),
  importMap: (id: string, csv: string, request_id: string) =>
    platformTransport.post<{ id: string; placed: number }>(importsPath(id), { csv, request_id }),
  exportMap: (id: string) =>
    platformTransport.getBlob(`${path}/${encodeURIComponent(id)}/well-map.csv`, 'text/csv'),
}
