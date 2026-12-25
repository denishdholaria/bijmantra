import { platformTransport } from '@/platform/auth/transport'

interface ManifestRow {
  well: string
  sample_id: string
  accession_id: string
  revision: number
}

interface ManifestPreview {
  sha256: string
  snapshot: { version: number; plate_id: string; rows: ManifestRow[] }
}

interface FrozenManifest extends ManifestPreview {
  id: string
  actor: { subject: string; email: string }
  recorded_at_ms: number
}

interface ManifestSummary {
  id: string
  recorded_at_ms: number
  well_count: number
}

interface Reconciliation {
  plate_changed: boolean
  matched: number
  unresolved_wells: string[]
  rows: { line: number; well: string; sample_id: string | null; accession_id: string | null; errors: string[] }[]
}

interface ReturnSummary {
  lab_handoff_id?: string
  source_sha256: string
  matched: number
  recorded_at_ms: number
}

export type ReturnIdentity = Pick<ReturnSummary, 'source_sha256' | 'lab_handoff_id'>

export async function fileChecksum(bytes: ArrayBuffer) {
  const digest = await crypto.subtle.digest('SHA-256', bytes)
  return Array.from(new Uint8Array(digest), byte => byte.toString(16).padStart(2, '0')).join('')
}

function verifyReturn(receipt: ReturnReceipt, manifest: string, expected: ReturnIdentity) {
  if (receipt.source_sha256 !== expected.source_sha256 || receipt.manifest_sha256 !== manifest ||
      receipt.lab_handoff_id !== expected.lab_handoff_id) {
    throw new Error('Could not verify the returned file, manifest or lab order. Reopen the record or retry with the same CSV.')
  }
  return receipt
}

interface ReturnReceipt {
  lab_handoff_id?: string
  source_sha256: string
  manifest_sha256: string
  report: Reconciliation
  actor: { subject: string; email: string }
  recorded_at_ms: number
}

interface ReturnCoverage {
  manifest_sha256: string
  saved_files: number
  matched_wells: string[]
  outstanding_wells: string[]
}

interface LabHandoffInput {
  expected_sha256: string
  export_receipt_id: string
  lab_namespace: string
  order_reference: string
  assay: string
}

interface LabHandoff extends Omit<LabHandoffInput, 'expected_sha256'> {
  id: string
  manifest_id: string
  manifest_version: number
  manifest_sha256: string
  actor: { subject: string; email: string }
  recorded_at_ms: number
}

export const labHandoffKey = (plate: string, id: string) => ['plate-lab-handoff', plate, id] as const
const returnQuery = (labId?: string, page?: number) => {
  const params = new URLSearchParams()
  if (page !== undefined) params.set('page', String(page))
  if (labId) params.set('lab_handoff_id', labId)
  return params.size ? `?${params}` : ''
}

export const manifestPageSize = 25
const listPath = (plate: string) => `/api/v2/genotyping/plates/${encodeURIComponent(plate)}/submission-manifests`
const recordPath = (plate: string, id: string) => `${listPath(plate)}/${encodeURIComponent(id)}`
const returnsPath = (plate: string, id: string) => `${recordPath(plate, id)}/reconciliations`
const handoffPath = (plate: string, id: string) => `${recordPath(plate, id)}/lab-handoff`

export const plateManifests = {
  list: (plate: string, page: number, signal: AbortSignal) =>
    platformTransport.get<ManifestSummary[]>(`${listPath(plate)}?page=${page}`, { signal }),
  preview: (plate: string) => platformTransport.get<ManifestPreview>(`${listPath(plate)}/preview`),
  freeze: (plate: string, request_id: string, expected_sha256: string) =>
    platformTransport.post<FrozenManifest>(listPath(plate), { request_id, expected_sha256 }),
  detail: (plate: string, id: string, signal: AbortSignal) =>
    platformTransport.get<FrozenManifest>(recordPath(plate, id), { signal }),
  download: async (plate: string, id: string, sha256: string) => {
    const { blob, headers } = await platformTransport.getBlobWithHeaders(
      `${recordPath(plate, id)}/snapshot.json`, 'application/json',
    )
    const receiptId = headers.get('x-plate-manifest-export-id')
    if (!receiptId || headers.get('x-plate-manifest-sha256') !== sha256) {
      throw new Error('The manifest export receipt is missing or does not match the selected manifest.')
    }
    const checksum = await fileChecksum(await blob.arrayBuffer())
    if (checksum !== sha256) throw new Error('The downloaded file did not match the manifest checksum.')
    return { blob, receiptId }
  },
  labHandoff: (plate: string, id: string, signal: AbortSignal) =>
    platformTransport.get<LabHandoff | null>(handoffPath(plate, id), { signal }),
  recordLabHandoff: (plate: string, id: string, input: LabHandoffInput) =>
    platformTransport.post<LabHandoff>(handoffPath(plate, id), input),
  reconcile: (plate: string, id: string, expected_sha256: string, csv: string, lab_handoff_id?: string) =>
    platformTransport.post<Reconciliation>(`${recordPath(plate, id)}/reconciliation-preview`, { expected_sha256, csv, lab_handoff_id }),
  saveReturn: async (plate: string, id: string, expected_sha256: string, csv: string, lab_handoff_id?: string) => {
    const source_sha256 = await fileChecksum(new TextEncoder().encode(csv).buffer)
    const receipt = await platformTransport.post<ReturnReceipt>(returnsPath(plate, id), { expected_sha256, csv, lab_handoff_id })
    return verifyReturn(receipt, expected_sha256, { source_sha256, lab_handoff_id })
  },
  returnCoverage: (plate: string, id: string, signal: AbortSignal, labId?: string) =>
    platformTransport.get<ReturnCoverage>(`${recordPath(plate, id)}/reconciliation-coverage${returnQuery(labId)}`, { signal }),
  returns: (plate: string, id: string, page: number, signal: AbortSignal, labId?: string) =>
    platformTransport.get<ReturnSummary[]>(`${returnsPath(plate, id)}${returnQuery(labId, page)}`, { signal }),
  savedReturn: async (plate: string, id: string, manifest: string, expected: ReturnIdentity, signal: AbortSignal) => {
    const path = `${returnsPath(plate, id)}/${encodeURIComponent(expected.source_sha256)}`
    return verifyReturn(await platformTransport.get<ReturnReceipt>(path, { signal }), manifest, expected)
  },
}

export type { FrozenManifest, ManifestRow }
