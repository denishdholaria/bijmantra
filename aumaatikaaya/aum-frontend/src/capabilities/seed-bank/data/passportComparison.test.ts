import { beforeEach, describe, expect, it, vi } from 'vitest'
import { comparePassportBatch, comparePassport, comparePassportPage, readPassportComparison } from './passportComparison'
import { platformTransport } from '@/platform/auth/transport'

vi.mock('@/platform/auth/transport', () => ({ platformTransport: { get: vi.fn(), getJsonWithHeaders: vi.fn() } }))

const id = '018f5f31-a61b-7cc2-9f6e-6f7a8d000001'
const saved = {
  accession_id: id, number: '0007', name: 'Alpha', common_crop_name: 'Rice', germplasm_pui: 'PUI-1',
  genus: 'Oryza', external_reference_source: 'fixture.catalog', external_reference_id: '000R',
}
const core = { germplasmDbId: id, accessionNumber: '0007', defaultDisplayName: 'Alpha', germplasmName: '0007' }
const full = { ...core, germplasmName: 'Alpha', commonCropName: 'Rice', germplasmPUI: 'PUI-1' }

describe('passport comparison', () => {
  it('distinguishes compatibility naming from a missing field or an unrecorded value', () => {
    const { rows, profile } = comparePassport(id, saved, { result: core })
    expect(profile).toBe('Compatibility')
    expect(rows.find(row => row.field === 'germplasmName')?.status).toBe('Matches')
    expect(rows.find(row => row.field === 'genus')?.status).toBe('Not returned')
    expect(rows.find(row => row.field === 'species')?.status).toBe('Not recorded')
  })

  it('compares leading zeros, external namespaces and values only present in BrAPI', () => {
    const { rows } = comparePassport(id, saved, { result: {
      ...full, accessionNumber: '7', species: 'sativa',
      externalReferences: [{ referenceSource: 'different.catalog', referenceId: '000R' }],
    } })
    expect(rows.filter(row => row.status === 'Differs').map(row => row.field))
      .toEqual(['accessionNumber', 'species', 'externalReferences'])
  })

  it('uses the number for an unnamed accession', () => {
    const { rows } = comparePassport(id, { ...saved, name: null }, {
      result: { ...full, defaultDisplayName: '0007', germplasmName: '0007' },
    })
    expect(rows.some(row => row.status === 'Differs')).toBe(false)
  })

  it('rejects mixed identities, incomplete projections and unrecognized fields', () => {
    expect(() => comparePassport(id, { ...saved, accession_id: 'wrong' }, { result: full })).toThrow()
    for (const result of [
      { ...full, germplasmDbId: '018f5f31-a61b-7cc2-9f6e-6f7a8d000002' },
      { ...core, germplasmPUI: 'PUI-1' }, { ...full, creation: {} },
      { ...full, externalReferences: [{ referenceSource: 'source' }] },
    ]) expect(() => comparePassport(id, saved, { result })).toThrow()
  })

  it('refuses to report an unreceipted passport response as a successful comparison', async () => {
    vi.mocked(platformTransport.getJsonWithHeaders)
      .mockResolvedValueOnce({ data: saved, headers: new Headers({ 'x-passport-read-id': id }) })
      .mockResolvedValueOnce({ data: { result: full }, headers: new Headers() })
    await expect(readPassportComparison(id)).rejects.toThrow()
  })
})

describe('import page comparison', () => {
  const batchId = '018f5f31-a61b-7cc2-9f6e-6f7a8d000007'
  const creation = {
    batch_id: batchId, mode: 'register', actor_issuer: 'local', actor_subject: 'tester',
    recorded_at: '2026-12-16T00:00:00Z',
  }
  const first = { id, number: '0007' }
  const second = { id: '018f5f31-a61b-7cc2-9f6e-6f7a8d000002', number: '0008' }
  const get = vi.mocked(platformTransport.getJsonWithHeaders)
  const signal = new AbortController().signal
  function queue(entry: typeof first, remote: typeof core, receiptId = crypto.randomUUID()) {
    const headers = new Headers({ 'x-passport-read-id': receiptId })
    const passport = 'germplasmPUI' in remote
    get.mockResolvedValueOnce({
      data: { ...saved, creation, accession_id: entry.id, number: entry.number }, headers,
    }).mockResolvedValueOnce({
      data: { result: { ...remote, accessionNumber: entry.number, germplasmDbId: entry.id } },
      headers: passport ? new Headers({ 'x-passport-read-id': crypto.randomUUID() }) : new Headers(),
    })
  }
  beforeEach(() => { get.mockReset() })

  it('distinguishes omitted fields from changed values and does not retain those values', async () => {
    queue(first, full)
    queue(second, { ...full, defaultDisplayName: 'Private changed value' })
    const result = await comparePassportPage(batchId, [first, second], signal)
    expect(result).toMatchObject([
      { id, differences: [], omissions: ['genus', 'externalReferences'] },
      { id: second.id, differences: ['defaultDisplayName'], omissions: ['genus', 'externalReferences'] },
    ])
    expect(JSON.stringify(result)).not.toContain('Private changed value')
    expect(get).toHaveBeenCalledTimes(4)
    for (const [, options] of get.mock.calls) expect(options).toEqual({ signal, cache: 'no-store' })
  })

  it('keeps compatibility reads distinct from passport receipt evidence', async () => {
    queue(first, core)
    await expect(comparePassportPage(batchId, [first], signal)).resolves.toMatchObject([
      { profile: 'Compatibility', brapiReceipt: null, omissions: ['commonCropName', 'germplasmPUI', 'genus', 'externalReferences'] },
    ])
  })

  it('rejects a different batch, changed catalogue number or missing attribution', async () => {
    queue(first, full)
    await expect(comparePassportPage(id, [first], signal)).rejects.toThrow()
    queue(first, full)
    await expect(comparePassportPage(batchId, [{ ...first, number: '7' }], signal)).rejects.toThrow()
    get.mockResolvedValueOnce({ data: saved, headers: new Headers({ 'x-passport-read-id': id }) })
      .mockResolvedValueOnce({ data: { result: core }, headers: new Headers() })
    await expect(comparePassportPage(batchId, [first], signal)).rejects.toThrow()
  })

  it('rejects mixed profiles and repeated receipt IDs', async () => {
    queue(first, full)
    queue(second, core)
    await expect(comparePassportPage(batchId, [first, second], signal)).rejects.toThrow()
    const receiptId = crypto.randomUUID()
    queue(first, full, receiptId)
    queue(second, full, receiptId)
    await expect(comparePassportPage(batchId, [first, second], signal)).rejects.toThrow()
  })

  it('stops reading on cancellation and rejects duplicate or oversized pages before fetching', async () => {
    await expect(comparePassportPage(batchId, [first, first], signal)).rejects.toThrow()
    await expect(comparePassportPage(batchId, Array.from({ length: 21 }, () =>
      ({ ...first, id: crypto.randomUUID() })), signal)).rejects.toThrow()
    expect(get).not.toHaveBeenCalled()
    const controller = new AbortController()
    queue(first, full)
    const result = comparePassportPage(batchId, [first, second], controller.signal)
    controller.abort()
    await expect(result).rejects.toThrow()
    expect(get).toHaveBeenCalledTimes(2)
  })

  const catalog = vi.mocked(platformTransport.get)
  const members = Array.from({ length: 21 }, (_, i) => ({
    id: crypto.randomUUID(), number: String(i).padStart(4, '0'), lifecycle_status: 'active', name: null,
  }))
  function pages(last = members[20], total = 21) {
    catalog.mockResolvedValueOnce({ data: members.slice(0, 20), pagination: { total: 21 } })
      .mockResolvedValueOnce({ data: [last], pagination: { total } })
  }

  it('checks across pages and reports progress without disclosing passport values', async () => {
    pages()
    members.forEach(member => queue(member, full))
    const progress = vi.fn()
    const result = await comparePassportBatch(batchId, 21, signal, progress)
    expect(result.map(row => row.id)).toEqual(members.map(member => member.id))
    expect(progress).toHaveBeenLastCalledWith(21)
    expect(JSON.stringify(result)).not.toContain(saved.germplasm_pui)
    expect(catalog.mock.calls.at(-1)?.[0]).toContain('offset=20&import_batch_id=' + batchId)
  })

  it('refuses duplicate accessions, changed totals and oversized batches before reading details', async () => {
    pages(members[0])
    await expect(comparePassportBatch(batchId, 21, signal, vi.fn())).rejects.toThrow()
    pages(members[20], 22)
    await expect(comparePassportBatch(batchId, 21, signal, vi.fn())).rejects.toThrow()
    await expect(comparePassportBatch(batchId, 1001, signal, vi.fn())).rejects.toThrow()
    expect(get).not.toHaveBeenCalled()
  })

  it('detects a repeated receipt across the page boundary', async () => {
    pages()
    const repeated = crypto.randomUUID()
    members.forEach((member, i) => queue(member, full, i % 20 === 0 ? repeated : crypto.randomUUID()))
    await expect(comparePassportBatch(batchId, 21, signal, vi.fn())).rejects.toThrow('Repeated')
  })
})
