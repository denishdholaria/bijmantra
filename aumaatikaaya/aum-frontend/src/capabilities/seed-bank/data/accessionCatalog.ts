import { z } from 'zod'
import { platformTransport } from '@/platform/auth/transport'

const endpoint = '/api/v2/seed-bank/accessions'
const accession = z.object({
  id: z.string(),
  number: z.string(),
  name: z.string().nullable(),
  lifecycle_status: z.enum(['active', 'retired']),
})
const page = z.object({
  data: z.array(accession),
  pagination: z.object({ total: z.number().int().nonnegative() }),
})
const passportFields = z.object({
  common_crop_name: z.string(),
  germplasm_pui: z.string(),
  genus: z.string().optional(),
  species: z.string().optional(),
  country_of_origin_code: z.string().optional(),
  external_reference_source: z.string().optional(),
  external_reference_id: z.string().optional(),
})
export const passportSchema = passportFields.extend({
  accession_id: z.string(),
  creation: z.object({
    batch_id: z.string().uuid(),
    mode: z.enum(['register', 'enrich']),
    actor_issuer: z.string(),
    actor_subject: z.string(),
    recorded_at: z.string().datetime({ offset: true }),
    source_sha256: z.string().regex(/^[0-9a-f]{64}$/).optional(),
  }).optional(),
})
const passportPreviewRecord = passportFields.extend({
  record: z.number().int().min(2),
  number: z.string(),
  name: z.string().nullable(),
})
const enrichmentTarget = accession.omit({ id: true }).extend({
  accession_id: z.string().uuid(),
  record: z.number().int().min(2),
})
export type EnrichmentTarget = z.infer<typeof enrichmentTarget>

const visibility = z.object({
  profile: z.enum(['compatibility', 'passport']),
  optional_fields: z.array(z.enum(['genus', 'species', 'countryOfOriginCode', 'externalReferences'])),
  source_sha256: z.string().regex(/^[0-9a-f]{64}$/),
})
export type PassportVisibility = z.infer<typeof visibility>
export type PassportPreviewRecord = z.infer<typeof passportPreviewRecord>

export type PassportImportMode = 'register' | 'enrich'

export const accessionCatalogKey = ['seed-bank', 'accession-catalog'] as const
export const accessionPassportKey = ['seed-bank', 'accession-passport'] as const
export const maxAccessionCsvBytes = 256 * 1024
export const maxPassportExchangeCsvBytes = 2 * 1024 * 1024
export const passportCsvHeader = 'number,name,common_crop_name,germplasm_pui'
export const expandedPassportCsvHeader = `${passportCsvHeader},genus,species,country_of_origin_code,external_reference_source,external_reference_id`

export async function accessionCsvSha256(csv: Blob) {
  const digest = await crypto.subtle.digest('SHA-256', await csv.arrayBuffer())
  return Array.from(new Uint8Array(digest), byte => byte.toString(16).padStart(2, '0')).join('')
}

async function fetchPassportExport(path: string, signal?: AbortSignal) {
  const { blob, headers } = await platformTransport.getBlobWithHeaders(path, 'text/csv', signal)
  const id = headers.get('x-passport-export-id')
  const sha256 = headers.get('x-passport-export-sha256')
  if (!id || !sha256 || !/^[0-9a-f]{64}$/.test(sha256)) {
    throw new Error('The passport CSV receipt is missing or invalid.')
  }
  if (await accessionCsvSha256(blob) !== sha256) {
    throw new Error('The passport CSV checksum did not match its receipt.')
  }
  return { blob, id, sha256 }
}

export const accessionCatalogReader = {
  async list(search: string, limit: number, offset: number, importBatchId: string | null = null, signal?: AbortSignal) {
    const query = new URLSearchParams({ search, limit: String(limit), offset: String(offset) })
    if (importBatchId !== null) query.set('import_batch_id', importBatchId)
    return page.parse(await platformTransport.get(`${endpoint}/catalog?${query}`, { signal, cache: 'no-store' }))
  },
  async get(id: string, signal?: AbortSignal) {
    const record = accession.parse(await platformTransport.get(`${endpoint}/${encodeURIComponent(id)}`, { signal, cache: 'no-store' }))
    if (record.id.toLowerCase() !== id.toLowerCase()) throw new Error('Expected the selected accession.')
    return record
  },
}

const fieldCollection = z.object({
  id: z.string().uuid(),
  accessionNumber: z.string().trim().min(1),
  genus: z.string().trim().min(1), species: z.string().trim().min(1), commonName: z.string().trim(),
  origin: z.string().trim().min(1), collectionDate: z.string(), collectorName: z.string(),
  latitude: z.number().min(-90).max(90).nullable(), longitude: z.number().min(-180).max(180).nullable(),
  altitude: z.number().nullable(), habitat: z.string(), sampleType: z.string(),
  seedCount: z.number().int().nonnegative().nullable(), notes: z.string(),
})
export type FieldCollection = z.infer<typeof fieldCollection>

export const accessionCatalog = {
  ...accessionCatalogReader,
  async syncCollection(input: FieldCollection) {
    const receipt = z.object({
      request_id: z.literal(input.id), accession_id: z.string().uuid(), recorded_at_ms: z.number().int(),
    })
    return receipt.parse(await platformTransport.post('/api/v2/seed-bank/field-collections', fieldCollection.parse(input)))
  },
  async lifecycle(id: string, signal: AbortSignal) {
    const path = `/api/v2/germplasm/accessions/${encodeURIComponent(id)}/lifecycle-events`
    return z.array(z.object({
      id: z.string().uuid(),
      accession_id: z.literal(id),
      event_type: z.enum(['retired', 'restored']),
      occurred_at: z.string().min(1),
      actor_id: z.string().uuid().nullable(),
      reason: z.string().nullable(),
      note: z.string().nullable(),
    })).parse(await platformTransport.get(path, { signal }))
  },
  async collection(id: string, signal: AbortSignal) {
    return z.object({
      actor_subject: z.string(), actor_issuer: z.string(), recorded_at: z.string(), details: fieldCollection,
    }).nullable().parse(await platformTransport.get(endpoint + '/' + encodeURIComponent(id) + '/field-collection', { signal }))
  },
  async register(number: string, name: string) {
    return accession.parse(await platformTransport.post(endpoint, { number, name: name || null }))
  },
  async importFile(file: File, requestId: string) {
    return z.object({ imported: z.number().int().positive(), batch_id: z.string().optional() }).parse(await platformTransport.request(
      `${endpoint}/import`,
      { method: 'POST', headers: { 'Content-Type': 'text/csv; charset=UTF-8', 'Idempotency-Key': requestId }, body: file },
    ))
  },
  async passport(id: string, signal?: AbortSignal) {
    const passport = passportSchema.nullable().parse(await platformTransport.get(
      `${endpoint}/${encodeURIComponent(id)}/passport`, { signal, cache: 'no-store' },
    ))
    if (passport && passport.accession_id.toLowerCase() !== id.toLowerCase()) {
      throw new Error('Passport does not match the selected accession.')
    }
    return passport
  },
  async importPassport(file: File, mode: PassportImportMode, requestId: string, review?: string) {
    const path = review ? 'import/reviewed' : 'import'
    return z.object({ imported: z.number().int().positive(), batch_id: z.string() }).parse(
      await platformTransport.request(`${endpoint}/passports/${path}?mode=${mode}`, {
        method: 'POST',
        headers: {
          'Content-Type': 'text/csv; charset=utf-8', 'Idempotency-Key': requestId,
          ...(review ? { 'X-Passport-Review': review } : {}),
        },
        body: file,
      }),
    )
  },
  async previewPassportImport(file: File, mode: PassportImportMode) {
    const preview = z.object({
      review_sha256: z.string().regex(/^[0-9a-f]{64}$/).optional(),
      visibility: visibility.optional(),
      valid: z.number().int().positive(),
      records: z.array(passportPreviewRecord).optional(),
      targets: z.array(enrichmentTarget).nullable().optional(),
    }).parse(
      await platformTransport.request(`${endpoint}/passports/preview?mode=${mode}&include_records=true&include_errors=true&include_visibility=true${mode === 'enrich' ? '&include_targets=true' : ''}`, {
        method: 'POST',
        headers: { 'Content-Type': 'text/csv; charset=utf-8' },
        body: file,
      }),
    )
    if (preview.visibility && preview.visibility.source_sha256 !== await accessionCsvSha256(file)) {
      throw new Error('The preview checksum differs from the selected CSV. Choose the file again.')
    }
    return preview
  },
  exportPassports(search: string, signal?: AbortSignal) {
    return fetchPassportExport(`${endpoint}/passports/export?${new URLSearchParams({ search })}`, signal)
  },
  exportPassportBatch(batchId: string, signal?: AbortSignal) {
    return fetchPassportExport(`${endpoint}/passports/imports/${encodeURIComponent(batchId)}/export`, signal)
  },
}
