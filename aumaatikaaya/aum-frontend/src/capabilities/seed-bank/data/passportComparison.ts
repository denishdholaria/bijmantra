import { z } from 'zod'
import { platformTransport } from '@/platform/auth/transport'
import { accessionCatalogReader, passportSchema } from './accessionCatalog'

const savedPassport = passportSchema.extend({
  number: z.string().min(1),
  name: z.string().nullable(),
})

const text = z.string().min(1)
const germplasm = z.object({
  germplasmDbId: z.string().uuid(),
  accessionNumber: text,
  defaultDisplayName: text,
  germplasmName: text,
})
const result = z.union([
  germplasm.extend({
    commonCropName: text,
    germplasmPUI: text,
    genus: text.optional(),
    species: text.optional(),
    countryOfOriginCode: text.optional(),
    externalReferences: z.array(z.object({ referenceSource: text, referenceId: text }).strict()).length(1).optional(),
  }).strict(),
  germplasm.strict(),
])

function compare(field: string, saved?: string, returned?: string) {
  const status = returned === undefined
    ? saved === undefined ? 'Not recorded' : 'Not returned'
    : saved === returned ? 'Matches' : 'Differs'
  return { field, saved, returned, status }
}

function reference(source?: string, id?: string) {
  if (source === undefined && id === undefined) return undefined
  if (!source || !id) throw new Error('Incomplete passport reference.')
  return JSON.stringify([source, id])
}

// Compare the actual responses. Absence alone cannot establish the sharing policy.
export function comparePassport(id: string, nativeBody: unknown, brapiBody: unknown) {
  const native = savedPassport.parse(nativeBody)
  const remote = z.object({ result }).parse(brapiBody).result
  if (id !== native.accession_id || id !== remote.germplasmDbId) {
    throw new Error('The accession identifiers do not agree.')
  }
  const passport = 'germplasmPUI' in remote ? remote : undefined
  const display = native.name ?? native.number
  const external = passport?.externalReferences?.[0]
  const rows = [
    compare('germplasmDbId', native.accession_id, remote.germplasmDbId),
    compare('accessionNumber', native.number, remote.accessionNumber),
    compare('defaultDisplayName', display, remote.defaultDisplayName),
    compare('germplasmName', passport ? display : native.number, remote.germplasmName),
    compare('commonCropName', native.common_crop_name, passport?.commonCropName),
    compare('germplasmPUI', native.germplasm_pui, passport?.germplasmPUI),
    compare('genus', native.genus, passport?.genus),
    compare('species', native.species, passport?.species),
    compare('countryOfOriginCode', native.country_of_origin_code, passport?.countryOfOriginCode),
    compare('externalReferences', reference(native.external_reference_source, native.external_reference_id),
      reference(external?.referenceSource, external?.referenceId)),
  ]
  return { rows, number: native.number, batchId: native.creation?.batch_id, profile: passport ? 'Passport' : 'Compatibility' }
}

const receipt = z.string().uuid()

export async function readPassportComparison(id: string, signal?: AbortSignal) {
  const key = encodeURIComponent(id)
  const [native, brapi] = await Promise.all([
    platformTransport.getJsonWithHeaders(`/api/v2/seed-bank/accessions/${key}/passport`, { cache: 'no-store', signal }),
    platformTransport.getJsonWithHeaders(`/brapi/v2/germplasm/${key}`, { cache: 'no-store', signal }),
  ])
  const comparison = comparePassport(id, native.data, brapi.data)
  const nativeReceipt = receipt.parse(native.headers.get('x-passport-read-id'))
  const brapiReceipt = brapi.headers.get('x-passport-read-id')
  if (comparison.profile === 'Passport') receipt.parse(brapiReceipt)
  else if (brapiReceipt !== null) throw new Error('Unexpected BrAPI passport receipt.')
  return { ...comparison, nativeReceipt, brapiReceipt }
}

export type PassportPageEntry = { id: string; number: string }
export const passportPageSize = 20

export async function comparePassportPage(batchId: string, entries: PassportPageEntry[], signal: AbortSignal) {
  const batch = z.string().uuid().parse(batchId).toLowerCase()
  if (!entries.length || entries.length > passportPageSize || new Set(entries.map(row => row.id)).size !== entries.length) {
    throw new Error('Invalid passport page.')
  }
  return compareEntries(batch, entries, signal)
}

export async function comparePassportBatch(batchId: string, total: number, signal: AbortSignal, progress: (done: number) => void) {
  const batch = receipt.parse(batchId).toLowerCase()
  if (!Number.isInteger(total) || total < 1 || total > 1000) throw new Error('Invalid passport batch size.')
  const entries: PassportPageEntry[] = []
  const ids = new Set<string>()
  const numbers = new Set<string>()
  for (let offset = 0; offset < total; offset += passportPageSize) {
    signal.throwIfAborted()
    const { data, pagination } = await accessionCatalogReader.list('', passportPageSize, offset, batch, signal)
    if (pagination.total !== total || data.length !== Math.min(passportPageSize, total - offset)) {
      throw new Error('The passport catalogue changed during review.')
    }
    for (const { id, number } of data) {
      if (ids.has(id) || numbers.has(number)) throw new Error('Repeated passport in the catalogue.')
      ids.add(id)
      numbers.add(number)
      entries.push({ id, number })
    }
  }
  return compareEntries(batch, entries, signal, progress)
}

async function compareEntries(batch: string, entries: PassportPageEntry[], signal: AbortSignal, progress?: (done: number) => void) {
  // Limit in-flight requests to the two detail reads for one accession.
  const results = []
  const receipts = new Set<string>()
  for (const { id, number } of entries) {
    signal.throwIfAborted()
    const comparison = await readPassportComparison(id, signal)
    signal.throwIfAborted()
    if (comparison.batchId !== batch || comparison.number !== number ||
        (results.length && results[0].profile !== comparison.profile)) {
      throw new Error('The saved passports or BrAPI profile changed during review.')
    }
    const { rows, profile, nativeReceipt, brapiReceipt } = comparison
    for (const receiptId of [nativeReceipt, brapiReceipt]) {
      if (receiptId === null) continue
      if (receipts.has(receiptId)) throw new Error('Repeated passport read receipt.')
      receipts.add(receiptId)
    }
    results.push({
      id, number, profile, nativeReceipt, brapiReceipt,
      differences: rows.filter(row => row.status === 'Differs').map(row => row.field),
      omissions: rows.filter(row => row.status === 'Not returned').map(row => row.field),
    })
    progress?.(results.length)
  }
  return results
}
