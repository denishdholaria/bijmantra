import { describe, expect, it, vi } from 'vitest'
import { platformTransport } from '@/platform/auth/transport'
import { plotEvents } from './plotEvents'

vi.mock('@/platform/auth/transport', () => ({ platformTransport: { getJsonWithHeaders: vi.fn() } }))

const study = crypto.randomUUID()
const plot = crypto.randomUUID()
const receipt = crypto.randomUUID()
const event = {
  id: crypto.randomUUID(), study_id: study, observation_unit_id: plot,
  name: 'Soil temperature', event_type: 'soil_temperature',
  observed_time: '2026-11-26T09:15:00+01:00', measurement_value: '18.40', measurement_unit: '°C',
  actor: { email: '', subject: 'recorder', issuer: 'local' }, recorded_at_ms: 1795680900000,
}
const read = vi.mocked(platformTransport.getJsonWithHeaders)
const signal = new AbortController().signal

function respond(data: unknown[], total: string, id?: string) {
  const headers = new Headers({ 'x-plot-event-total': total })
  if (id) headers.set('x-plot-event-read-id', id)
  read.mockResolvedValueOnce({ data, headers })
}

describe('measured plot event pages', () => {
  it('only requests displayed rows and uses the scoped total to reach the final event', async () => {
    const rows = Array.from({ length: 50 }, () => ({ ...event, id: crypto.randomUUID() }))
    respond(rows, '51', receipt)
    expect(await plotEvents.list(study, plot, 0, signal)).toEqual({ rows, receipt, hasNext: true })
    expect(read).toHaveBeenLastCalledWith(
      `/api/v2/phenotyping/studies/${study}/plot-events?observation_unit_id=${plot}&limit=50&offset=0`,
      { signal, cache: 'no-store' },
    )
    const last = crypto.randomUUID()
    respond([event], '51', last)
    expect(await plotEvents.list(study, plot, 1, signal)).toEqual({ rows: [event], receipt: last, hasNext: false })
  })

  it('accepts an empty page without a receipt', async () => {
    respond([], '0')
    expect(await plotEvents.list(study, plot, 0, signal)).toEqual({ rows: [], receipt: null, hasNext: false })
  })

  it.each([
    { reason: 'missing receipt', data: [event], total: '1', id: undefined },
    { reason: 'invalid receipt', data: [event], total: '1', id: 'unknown' },
    { reason: 'unexpected receipt', data: [], total: '0', id: receipt },
    { reason: 'wrong study', data: [{ ...event, study_id: crypto.randomUUID() }], total: '1', id: receipt },
    { reason: 'wrong plot', data: [{ ...event, observation_unit_id: crypto.randomUUID() }], total: '1', id: receipt },
    { reason: 'partial page', data: [event], total: '2', id: receipt },
    { reason: 'invalid total', data: [event], total: '-1', id: receipt },
  ])('withholds the page on $reason', async ({ data, total, id }) => {
    respond(data, total, id)
    await expect(plotEvents.list(study, plot, 0, signal)).rejects.toThrow('Could not verify')
  })
})
