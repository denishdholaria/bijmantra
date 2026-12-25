import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import { publishAuthToken } from '@/platform/auth/current-token'
import { WasmGBLUP } from './WasmGBLUP'

describe('GRM analysis workflow', () => {
  beforeEach(() => {
    publishAuthToken('test-session-token')
  })

  afterEach(() => {
    publishAuthToken(null)
    vi.restoreAllMocks()
  })

  it('submits a real dosage table, retrieves the persisted run, and renders the labeled matrix', async () => {
    const fetchMock = vi.spyOn(globalThis, 'fetch').mockImplementation(async (input, init) => {
      const url = String(input)
      if (url === '/api/v2/compute/grm') {
        expect(JSON.parse(String(init?.body))).toEqual({
          individual_ids: ['line-a', 'line-b', 'line-c'],
          marker_ids: ['marker-1'],
          genotypes: [[0], [1], [2]],
        })
        return new Response(JSON.stringify({ id: 'run-1' }), { status: 201 })
      }
      if (url === '/api/v2/compute/runs/run-1') {
        return new Response(JSON.stringify({
          id: 'run-1',
          method_id: 'bijmantra.genomics.grm.vanraden1',
          method_version: '1.0.0',
          implementation_version: 'aum-compute/0.1.0',
          input_sha256: '015abd7f5cc57a2dd94b7590f04ad8084273905ee33ec5cebeae62276a97f862',
          status: 'succeeded',
          input: { individual_ids: ['line-a', 'line-b', 'line-c'], marker_ids: ['marker-1'], genotypes: [[0], [1], [2]] },
          result: {
            individual_ids: ['line-a', 'line-b', 'line-c'],
            marker_ids: ['marker-1'],
            individual_count: 3,
            marker_count: 1,
            matrix: [[2, 0, -2], [0, 0, 0], [-2, 0, 2]],
          },
          error: null,
          submitted_at: 1,
          completed_at: 2,
          events: [],
        }))
      }
      return new Response(JSON.stringify({ error: `Unexpected endpoint: ${url}` }), { status: 500 })
    })

    render(<WasmGBLUP />)
    fireEvent.change(screen.getByLabelText(/Or paste TSV data/i), {
      target: { value: 'individual_id\tmarker-1\nline-a\t0\nline-b\t1\nline-c\t2' },
    })
    fireEvent.click(screen.getByRole('button', { name: /Run and save GRM analysis/i }))

    await screen.findByText(/Run run-1/)
    expect(screen.getByText('succeeded')).toBeInTheDocument()
    expect(screen.getByText(/Submitted JSON SHA-256 .*015abd7f/)).toBeInTheDocument()
    expect(screen.getByRole('table', { name: /VanRaden 1 genomic relationship matrix/i })).toBeInTheDocument()
    expect(screen.getAllByText('2.000000')).toHaveLength(2)
    expect(screen.getAllByText('-2.000000')).toHaveLength(2)
    expect(fetchMock).toHaveBeenCalledTimes(2)
    expect(new Headers(fetchMock.mock.calls[0][1]?.headers).get('authorization')).toBe('Bearer test-session-token')
    expect(fetchMock.mock.calls.map(([url]) => String(url))).toEqual([
      '/api/v2/compute/grm',
      '/api/v2/compute/runs/run-1',
    ])
  })

  it('shows validation errors without submitting malformed input', async () => {
    const fetchMock = vi.spyOn(globalThis, 'fetch')
    render(<WasmGBLUP />)
    fireEvent.change(screen.getByLabelText(/Or paste TSV data/i), {
      target: { value: 'individual_id\tmarker-1\nline-a\t0\nline-b\t2.1' },
    })
    fireEvent.click(screen.getByRole('button', { name: /Run and save GRM analysis/i }))

    expect(await screen.findByText(/must be in \[0, 2\]/)).toBeInTheDocument()
    expect(fetchMock).not.toHaveBeenCalled()
  })

  it('loads a failed persisted run when the scientific kernel rejects the data', async () => {
    vi.spyOn(globalThis, 'fetch').mockImplementation(async (input) => {
      if (String(input) === '/api/v2/compute/grm') {
        return new Response(JSON.stringify({ error: 'no informative marker variation', run_id: 'failed-1' }), { status: 422 })
      }
      return new Response(JSON.stringify({
        id: 'failed-1',
        method_id: 'bijmantra.genomics.grm.vanraden1',
        method_version: '1.0.0',
        implementation_version: 'aum-compute/0.1.0',
        input_sha256: null,
        status: 'failed',
        input: { individual_ids: ['line-a', 'line-b'], marker_ids: ['marker-1'], genotypes: [[0], [0]] },
        result: null,
        error: 'no informative marker variation',
        submitted_at: 1,
        completed_at: 2,
        events: [],
      }))
    })
    render(<WasmGBLUP />)
    fireEvent.change(screen.getByLabelText(/Or paste TSV data/i), {
      target: { value: 'individual_id\tmarker-1\nline-a\t0\nline-b\t0' },
    })
    fireEvent.click(screen.getByRole('button', { name: /Run and save GRM analysis/i }))

    await waitFor(() => expect(screen.getByText('failed')).toBeInTheDocument())
    expect(screen.getByText(/Failed run retained: failed-1/)).toBeInTheDocument()
    expect(screen.getByText(/no informative marker variation/i)).toBeInTheDocument()
    expect(screen.queryByRole('table')).not.toBeInTheDocument()
  })
})
