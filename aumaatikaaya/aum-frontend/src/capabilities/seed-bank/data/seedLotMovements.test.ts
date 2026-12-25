import { beforeEach, describe, expect, it, vi } from 'vitest'
import { platformTransport } from '@/platform/auth/transport'
import { seedLotMovements, type MovementInput } from './seedLotMovements'

vi.mock('@/platform/auth/transport', () => ({ platformTransport: { post: vi.fn(), getJsonWithHeaders: vi.fn() } }))

const post = vi.mocked(platformTransport.post)
const lot = crypto.randomUUID()
const id = crypto.randomUUID()
const input: MovementInput = {
  kind: 'lot_transfer', quantity: '0002', unit: 'seed', reason: 'Two seeds for the trial',
  from_vault_id: crypto.randomUUID(), to_vault_id: crypto.randomUUID(), to_lot_id: crypto.randomUUID(),
}
const receipt = {
  ...input, id, lot_id: lot, quantity: '2', actor: { issuer: 'local', subject: 'custodian' },
  recorded_at_ms: 1797385610000, stocktake_date: null, stocktake_reference: null,
}

describe('Seed Bank movement confirmation', () => {
  beforeEach(() => { post.mockReset() })

  it('submits the original request UUID and accepts canonical whole seeds', async () => {
    post.mockResolvedValueOnce(receipt)
    await expect(seedLotMovements.record(lot, id, input)).resolves.toEqual(receipt)
    expect(post).toHaveBeenCalledWith(`/api/v2/seed-bank/seed-lots/${lot}/movements`, { ...input, request_id: id })
  })

  it.each([
    { id: crypto.randomUUID() }, { lot_id: crypto.randomUUID() }, { kind: 'issue' }, { unit: 'g' },
    { from_vault_id: null }, { to_vault_id: input.from_vault_id }, { to_lot_id: lot },
    { reason: 'Other reason' }, { quantity: '3' }, { quantity: '2.0' }, { quantity: '2e0' },
    { recorded_at_ms: 0 }, { actor: { issuer: 'local', subject: '' } },
  ])('refuses to confirm a mismatched or incomplete transfer %o', async change => {
    post.mockResolvedValueOnce({ ...receipt, ...change })
    await expect(seedLotMovements.record(lot, id, input)).rejects.toThrow('Receipt does not match')
  })

  it('distinguishes one microgram in a mass beyond safe floating-point precision', async () => {
    const mass = { ...input, unit: 'kg' as const, quantity: '9007199.254740993' }
    const canonical = { ...receipt, unit: 'g', quantity: '9007199254.740993' }
    post.mockResolvedValueOnce(canonical).mockResolvedValueOnce({ ...canonical, quantity: '9007199254.740992' })
    await expect(seedLotMovements.record(lot, id, mass)).resolves.toEqual(canonical)
    await expect(seedLotMovements.record(lot, id, mass)).rejects.toThrow('Receipt does not match')
  })

  it('requires the exact stocktake reference and date, including zero openings', async () => {
    const opening: MovementInput = {
      kind: 'opening', unit: 'kg', quantity: '0.000', reason: 'Empty lot', to_vault_id: input.to_vault_id,
      stocktake_date: '2026-12-01', stocktake_reference: 'ST-0007',
    }
    const confirmed = { ...opening, id, lot_id: lot, unit: 'g', quantity: '0', from_vault_id: null,
      actor: receipt.actor, recorded_at_ms: receipt.recorded_at_ms }
    post.mockResolvedValueOnce(confirmed)
      .mockResolvedValueOnce({ ...confirmed, stocktake_date: '2026-12-02' })
      .mockResolvedValueOnce({ ...confirmed, stocktake_reference: 'ST-7' })
    await expect(seedLotMovements.record(lot, id, opening)).resolves.toEqual(confirmed)
    await expect(seedLotMovements.record(lot, id, opening)).rejects.toThrow('Receipt does not match')
    await expect(seedLotMovements.record(lot, id, opening)).rejects.toThrow('Receipt does not match')
  })
})

describe('Stock history verification', () => {
  const accession = crypto.randomUUID()
  const readId = crypto.randomUUID()
  const get = vi.mocked(platformTransport.getJsonWithHeaders)
  const vault = { vault_id: input.from_vault_id, vault_name: 'North', quantity: '5' }
  const opening = {
    ...receipt, id: crypto.randomUUID(), kind: 'opening', quantity: '7', from_vault_id: null,
    to_vault_id: vault.vault_id, to_lot_id: undefined, stocktake_date: '2026-12-01', stocktake_reference: 'ST-01',
  }
  const sums = {
    movement_count: 2, opening: '7', received: '0', issued: '0', correction_in: '0', correction_out: '0',
    transfer_in: '0', transfer_out: '2', relocated: '0',
  }
  const ledger = {
    lot_id: lot, accession_id: accession, balances: [vault], unit: 'seed', total: '5',
    reconciliation: sums, movements: [receipt, opening], next_offset: null,
  }
  function read(changes = {}, header: string = readId, offset = 0) {
    get.mockResolvedValueOnce({ data: { ...ledger, ...changes }, headers: new Headers({ 'x-seed-lot-read-id': header }) })
    return seedLotMovements.get(lot, offset, new AbortController().signal, accession)
  }

  it('binds the read receipt to the selected lot and distinguishes unopened stock from zero', async () => {
    await expect(read()).resolves.toMatchObject({ total: '5', readId })
    await expect(read({ unit: null, total: null, balances: [], reconciliation: null, movements: [] }))
      .resolves.toMatchObject({ total: null, readId })
    await expect(read({}, '')).rejects.toThrow()
  })

  it.each([
    { lot_id: id }, { accession_id: id }, { total: '05.0' }, { total: '6' }, { unit: 'kg' },
    { reconciliation: null }, { reconciliation: { ...sums, transfer_out: '3' } },
    { balances: [{ ...vault, quantity: '4' }] }, { balances: [vault, { ...vault, quantity: '0' }] },
    { balances: [{ ...vault, quantity: '4' }, { ...vault, vault_id: crypto.randomUUID(), quantity: '1' }] },
    { movements: [opening, opening] }, { movements: [opening] }, { next_offset: 50 },
    { movements: [{ ...receipt, lot_id: id }, opening] }, { movements: [{ ...receipt, unit: 'g' }, opening] },
    { movements: [{ ...receipt, quantity: '1' }, opening] },
  ])('refuses inconsistent history %o', async change => {
    await expect(read(change)).rejects.toThrow('Stock history')
  })

  it('checks a partial page against exact all-history figures without double counting vault transfers', async () => {
    const mass = '9007199254.740993'
    const page = {
      unit: 'g', total: mass, balances: [{ ...vault, quantity: mass }],
      reconciliation: { ...sums, opening: mass, movement_count: 51, relocated: '20', transfer_out: '0' },
      movements: [{ ...opening, unit: 'g', quantity: mass }],
    }
    await expect(read(page, readId, 50)).resolves.toMatchObject({ total: mass })
    await expect(read({ ...page, balances: [{ ...vault, quantity: '9007199254.740992' }] }, readId, 50)).rejects.toThrow()
  })
})
