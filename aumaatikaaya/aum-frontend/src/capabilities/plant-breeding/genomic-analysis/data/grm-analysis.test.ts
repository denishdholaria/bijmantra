import { afterEach, describe, expect, it, vi } from 'vitest'

import { publishAuthToken } from '@/platform/auth/current-token'
import { parseGrmTsv, submitGrmAnalysis } from './grm-analysis'

describe('GRM analysis data contract', () => {
  afterEach(() => {
    publishAuthToken(null)
    vi.restoreAllMocks()
  })

  it('parses individual-major dosage tables without changing identity or order', () => {
    const parsed = parseGrmTsv('individual_id\tm1\tm2\nline-a\t0\t0.5\nline-b\t2\t1.5')
    expect(parsed).toEqual({
      input: {
        individual_ids: ['line-a', 'line-b'],
        marker_ids: ['m1', 'm2'],
        genotypes: [[0, 0.5], [2, 1.5]],
      },
      individualCount: 2,
      markerCount: 2,
    })
  })

  it.each([
    ['wrong first column', 'sample\tm1\na\t0\nb\t2', /first header/],
    ['duplicate individual', 'individual_id\tm1\na\t0\na\t2', /Individual IDs must be unique/],
    ['duplicate marker', 'individual_id\tm1\tm1\na\t0\t1\nb\t2\t1', /Marker IDs must be unique/],
    ['missing dosage', 'individual_id\tm1\na\t0\nb\t', /numeric dosage/],
    ['out-of-range dosage', 'individual_id\tm1\na\t0\nb\t2.1', /must be in \[0, 2\]/],
    ['ragged row', 'individual_id\tm1\tm2\na\t0\nb\t1\t2', /must contain one individual/],
    ['blank line', 'individual_id\tm1\na\t0\n\nb\t2', /Blank rows/],
  ])('rejects %s', (_label, text, message) => {
    expect(() => parseGrmTsv(text)).toThrow(message)
  })

  it('submits with the current bearer token and reads the result back by run ID', async () => {
    publishAuthToken('typed-client-token')
    const fetchMock = vi.spyOn(globalThis, 'fetch').mockImplementation(async (input, init) => {
      const url = String(input)
      if (url === '/api/v2/compute/grm') {
        expect(JSON.parse(String(init?.body))).toMatchObject({
          individual_ids: ['line-a', 'line-b'],
          marker_ids: ['m1'],
          genotypes: [[0], [2]],
        })
        return new Response(JSON.stringify({ id: 'run-123' }), { status: 201 })
      }
      if (url === '/api/v2/compute/runs/run-123') {
        return new Response(JSON.stringify({ id: 'run-123', status: 'succeeded', result: { matrix: [[2, -2], [-2, 2]] } }))
      }
      return new Response('unexpected request', { status: 500 })
    })

    const run = await submitGrmAnalysis({
      individual_ids: ['line-a', 'line-b'],
      marker_ids: ['m1'],
      genotypes: [[0], [2]],
    })
    expect(run.id).toBe('run-123')
    expect(run.status).toBe('succeeded')
    expect(fetchMock).toHaveBeenCalledTimes(2)
    expect(new Headers(fetchMock.mock.calls[0][1]?.headers).get('authorization')).toBe('Bearer typed-client-token')
  })
})
