import { z } from 'zod'
import { platformTransport } from '@/platform/auth/transport'

export type StockUnit = 'seed' | 'g' | 'kg'
export type MovementKind = 'opening' | 'receipt' | 'issue' | 'transfer' | 'lot_transfer' | 'correction'

export interface MovementInput {
  kind: MovementKind
  quantity: string
  unit: StockUnit
  reason: string
  from_vault_id?: string
  to_vault_id?: string
  to_lot_id?: string
  stocktake_reference?: string
  stocktake_date?: string
}

function path(lot: string) {
  return `/api/v2/seed-bank/seed-lots/${encodeURIComponent(lot)}/movements`
}

// Match the native ledger's whole seeds and integer micrograms without floating-point rounding.
function scaled(quantity: string, unit: StockUnit) {
  const places = unit === 'seed' ? 0 : unit === 'g' ? 6 : 9
  const [whole, fraction = ''] = quantity.split('.')
  if (quantity.length > 32 || !/^\d+(?:\.\d+)?$/.test(quantity) || fraction.length > places) return null
  return BigInt(whole + fraction.padEnd(places, '0'))
}

const receiptSchema = z.object({
  id: z.string().uuid(),
  lot_id: z.string().uuid(),
  kind: z.enum(['opening', 'receipt', 'issue', 'transfer', 'lot_transfer', 'correction']),
  quantity: z.string(),
  unit: z.enum(['seed', 'g']),
  reason: z.string().min(1),
  from_vault_id: z.string().uuid().nullish(),
  to_vault_id: z.string().uuid().nullish(),
  to_lot_id: z.string().uuid().nullish(),
  stocktake_reference: z.string().nullish(),
  stocktake_date: z.string().nullish(),
  actor: z.object({ issuer: z.string().min(1), subject: z.string().min(1) }),
  recorded_at_ms: z.number().int().positive().max(8_640_000_000_000_000),
})

function verifyReceipt(body: unknown, lotId: string, requestId: string, input: MovementInput) {
  const receipt = receiptSchema.safeParse(body).data
  const expected = scaled(input.quantity, input.unit)
  if (!receipt || receipt.id !== requestId || receipt.lot_id !== lotId ||
      receipt.kind !== input.kind || receipt.reason !== input.reason ||
      receipt.unit !== (input.unit === 'kg' ? 'g' : input.unit) ||
      expected === null || scaled(receipt.quantity, receipt.unit) !== expected ||
      (receipt.from_vault_id ?? undefined) !== input.from_vault_id ||
      (receipt.to_vault_id ?? undefined) !== input.to_vault_id ||
      (receipt.to_lot_id ?? undefined) !== input.to_lot_id ||
      (receipt.stocktake_reference ?? undefined) !== input.stocktake_reference ||
      (receipt.stocktake_date ?? undefined) !== input.stocktake_date) {
    throw new Error('Receipt does not match the submitted movement.')
  }
  return receipt
}

const uuid = z.string().uuid()
const historySchema = z.object({
  lot_id: uuid,
  accession_id: uuid.nullable(),
  unit: z.enum(['seed', 'g']).nullable(),
  total: z.string().nullable(),
  balances: z.array(z.object({
    vault_id: uuid, vault_name: z.string(), vault_location: z.string().optional(), quantity: z.string(),
  })),
  reconciliation: z.object({
    movement_count: z.number().int().positive(),
    opening: z.string(), received: z.string(), issued: z.string(), relocated: z.string(),
    transfer_in: z.string(), transfer_out: z.string(), correction_in: z.string(), correction_out: z.string(),
  }).nullable(),
  movements: z.array(receiptSchema.extend({ brapi_batch_id: uuid.optional() })).max(50),
  next_offset: z.number().int().positive().nullable(),
})

export type LotMovements = z.infer<typeof historySchema> & { readId: string }

function invalidHistory(): never {
  throw new Error('Stock history does not match the lot, read receipt or balances. Reload before recording a movement.')
}

function verifyHistory(body: unknown, headers: Headers, lot: string, accession: string | undefined, offset: number): LotMovements {
  const page = historySchema.safeParse(body).data
  const readId = uuid.safeParse(headers.get('x-seed-lot-read-id')).data
  if (!page || !readId || page.lot_id !== lot || page.accession_id !== (accession ?? null)) invalidHistory()
  const { unit, total, reconciliation: sums, balances, movements, next_offset } = page
  if (unit === null) {
    if (total !== null || sums || balances.length || movements.length || next_offset !== null || offset) invalidHistory()
    return { ...page, readId }
  }
  if (!sums || total === null || !balances.length || movements.length !== Math.min(50, sums.movement_count - offset) ||
      next_offset !== (sums.movement_count > offset + 50 ? offset + 50 : null)) invalidHistory()

  const amount = (quantity: string) => scaled(quantity, unit) ?? invalidHistory()
  const positions = new Map(balances.map(row => [row.vault_id, amount(row.quantity)]))
  const net = amount(sums.opening) + amount(sums.received) + amount(sums.transfer_in) + amount(sums.correction_in)
    - amount(sums.issued) - amount(sums.transfer_out) - amount(sums.correction_out)
  if (positions.size !== balances.length || amount(total) !== net ||
      [...positions.values()].reduce((sum, value) => sum + value, 0n) !== net) invalidHistory()

  // Deduct the visible receipts from their all-history categories. Vault relocations have no net effect.
  const remaining = {
    opening: amount(sums.opening), receipt: amount(sums.received), issue: amount(sums.issued),
    transfer: amount(sums.relocated), transfer_in: amount(sums.transfer_in), transfer_out: amount(sums.transfer_out),
    correction_in: amount(sums.correction_in), correction_out: amount(sums.correction_out),
  }
  const seen = new Set<string>()
  let openings = 0
  for (const row of movements) {
    const { kind, from_vault_id: from, to_vault_id: to } = row
    const incoming = row.to_lot_id === lot
    if (row.unit !== unit || seen.has(row.id) || (row.lot_id !== lot && !incoming) ||
        (kind === 'lot_transfer') !== !!row.to_lot_id || row.lot_id === row.to_lot_id) invalidHistory()
    seen.add(row.id)
    if (kind === 'opening') {
      openings++
      if (!row.stocktake_reference || !row.stocktake_date) invalidHistory()
    }
    const debit = kind === 'issue' || kind === 'transfer' || kind === 'lot_transfer' || (kind === 'correction' && !!from)
    const credit = kind !== 'issue' && !(kind === 'correction' && !!from)
    if (debit !== !!from || credit !== !!to || (kind === 'transfer' && from === to)) invalidHistory()
    const value = amount(row.quantity)
    if (value === 0n && kind !== 'opening') invalidHistory()
    const category = kind === 'lot_transfer' ? (incoming ? 'transfer_in' : 'transfer_out')
      : kind === 'correction' ? (from ? 'correction_out' : 'correction_in') : kind
    remaining[category] -= value
    if (remaining[category] < 0n) invalidHistory()
    if (from && !incoming) positions.set(from, (positions.get(from) ?? invalidHistory()) + value)
    if (to && (!row.to_lot_id || incoming)) positions.set(to, (positions.get(to) ?? invalidHistory()) - value)
  }
  if (openings > 1 || (openings && remaining.opening !== 0n)) invalidHistory()
  if (!offset && next_offset === null && (openings !== 1 || Object.values(remaining).some(value => value !== 0n) ||
      [...positions.values()].some(value => value !== 0n))) invalidHistory()
  return { ...page, readId }
}

export const seedLotMovements = {
  async get(lot: string, offset: number, signal: AbortSignal, accession?: string) {
    const { data, headers } = await platformTransport.getJsonWithHeaders(`${path(lot)}?offset=${offset}`, { signal, cache: 'no-store' })
    return verifyHistory(data, headers, lot, accession, offset)
  },
  async record(lot: string, request_id: string, input: MovementInput) {
    const body = await platformTransport.post<unknown>(path(lot), { ...input, request_id })
    return verifyReceipt(body, lot, request_id, input)
  },
}
