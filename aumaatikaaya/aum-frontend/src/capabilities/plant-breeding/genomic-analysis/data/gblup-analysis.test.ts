import { afterEach, describe, expect, it, vi } from 'vitest'

import { publishAuthToken } from '@/platform/auth/current-token'
import { parseGblupTsv, submitGblupAnalysis } from './gblup-analysis'

describe('GBLUP analysis data contract', () => {
  afterEach(() => {
    publishAuthToken(null)
    vi.restoreAllMocks()
  })

  it('parses phenotype tables without changing identity or order', () => {
    const parsed = parseGblupTsv('genotype_id\tphenotype\tenv\nline-a\t1.5\t0\nline-b\t2.5\t1')
    expect(parsed).toEqual({
      input: {
        genotype_ids: [],
        phenotype_genotype_ids: ['line-a', 'line-b'],
        phenotype_values: [1.5, 2.5],
        fixed_effects: [[0], [1]],
        fixed_effect_labels: ['env'],
      },
      recordCount: 2,
      fixedEffectCount: 1,
    })
  })

  it.each([
    ['wrong first header', 'sample\tphenotype\na\t1', /first two headers/],
    ['missing fixed effect', 'genotype_id\tphenotype\tenv\na\t1\t', /numeric/],
    ['non-finite phenotype', 'genotype_id\tphenotype\na\tNaN', /non-finite phenotype/],
  ])('rejects %s', (_label, text, message) => {
    expect(() => parseGblupTsv(text)).toThrow(message)
  })

  it('submits with the current bearer token and reads the result back by run ID', async () => {
    publishAuthToken('typed-client-token')
    const fetchMock = vi.spyOn(globalThis, 'fetch').mockImplementation(async (input, init) => {
      const url = String(input)
      if (url === '/api/v2/compute/gblup') {
        return new Response(JSON.stringify({ id: 'run-456' }), { status: 201 })
      }
      if (url === '/api/v2/compute/runs/run-456') {
        return new Response(JSON.stringify({ id: 'run-456', status: 'succeeded', result: { breeding_values: [1, 2] } }))
      }
      return new Response('unexpected request', { status: 500 })
    })

    const run = await submitGblupAnalysis({
      genotype_ids: ['g0', 'g1'],
      grm: [[1, 0], [0, 1]],
      phenotype_genotype_ids: ['g0', 'g1'],
      phenotype_values: [1, 2],
      fixed_effects: [[1], [1]],
      fixed_effect_labels: ['intercept'],
    })
    expect(run.id).toBe('run-456')
    expect(run.status).toBe('succeeded')
    expect(fetchMock).toHaveBeenCalledTimes(2)
    expect(new Headers(fetchMock.mock.calls[0][1]?.headers).get('authorization')).toBe('Bearer typed-client-token')
  })
})
