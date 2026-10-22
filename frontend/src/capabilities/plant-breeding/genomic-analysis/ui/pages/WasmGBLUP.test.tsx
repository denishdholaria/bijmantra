import type { ReactNode } from 'react'

import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import { beforeEach, describe, expect, it, vi } from 'vitest'

import { WasmGBLUP } from './WasmGBLUP'

vi.mock('sonner', () => ({
  toast: {
    success: vi.fn(),
    error: vi.fn(),
  },
}))

vi.mock('recharts', () => {
  const Mock = ({ children }: { children?: ReactNode }) => <div>{children}</div>
  return {
    ResponsiveContainer: Mock,
    ScatterChart: Mock,
    Scatter: Mock,
    XAxis: Mock,
    YAxis: Mock,
    CartesianGrid: Mock,
    Tooltip: Mock,
  }
})

describe('WasmGBLUP compute-cell mode', () => {
  beforeEach(() => {
    vi.clearAllMocks()

    class MockResizeObserver {
      observe() {}
      unobserve() {}
      disconnect() {}
    }

    global.ResizeObserver = MockResizeObserver as unknown as typeof ResizeObserver

    global.fetch = vi.fn(async (input: RequestInfo | URL, init?: RequestInit): Promise<Response> => {
      const url = String(input)
      const body = init?.body ? JSON.parse(String(init.body)) : {}

      if (url === '/api/v2/compute/jobs' && body.method === 'grm-vanraden1') {
        return new Response(JSON.stringify({
          publicId: '01999999-0000-7000-8000-000000000001',
          code: 'TEST-GRM-1',
          method: 'grm-vanraden1',
          kernelVersion: 'kinship-1',
          inputsDigest: '0'.repeat(64),
          inputs: body.inputs,
          result: {
            matrix: { rows: 2, cols: 2, valuesRowMajor: [1, 0.2, 0.2, 1] },
            nMarkersUsed: 500,
            meanDiagonal: 1,
            meanOffDiagonal: 0.2,
          },
          sourceRefs: [],
          assumptions: 'test',
          tolerance: 'rel 1e-9 abs 1e-12',
          replayed: false,
        })
        )
      }

      if (url === '/api/v2/compute/jobs' && body.method === 'gblup') {
        return new Response(JSON.stringify({
          publicId: '01999999-0000-7000-8000-000000000002',
          code: 'TEST-GBLUP-1',
          method: 'gblup',
          kernelVersion: 'blup-1',
          inputsDigest: '0'.repeat(64),
          inputs: body.inputs,
          result: { values: [1.25, -0.5] },
          sourceRefs: [],
          assumptions: 'test',
          tolerance: 'rel 1e-9 abs 1e-12',
          replayed: false,
        })
        )
      }

      return new Response(JSON.stringify({ detail: `Unexpected endpoint: ${url}` }), {
        status: 500,
      })
    }) as unknown as typeof fetch
  })

  it('uses compute-cell jobs for G-matrix and GBLUP, never browser engines', async () => {
    render(<WasmGBLUP />)

    fireEvent.click(screen.getByRole('button', { name: /step 1: calculate g-matrix/i }))

    await waitFor(() => {
      expect(global.fetch).toHaveBeenCalledWith(
        '/api/v2/compute/jobs',
        expect.objectContaining({ method: 'POST' }),
      )
    })

    const runGblupButton = screen.getByRole('button', { name: /step 2: run gblup/i })
    await waitFor(() => expect(runGblupButton).toBeEnabled())

    fireEvent.click(runGblupButton)

    await waitFor(() => {
      const bodies = vi.mocked(global.fetch).mock.calls.map(([, init]) =>
        JSON.parse(String((init as RequestInit)?.body ?? '{}')),
      )
      expect(bodies.map((b) => b.method)).toContain('gblup')
    })

    const requestedUrls = vi.mocked(global.fetch).mock.calls.map(([url]) => String(url))
    expect(requestedUrls).not.toContain('/api/v2/compute/grm')
    expect(requestedUrls).not.toContain('/api/v2/compute/gblup')
    expect(requestedUrls).not.toContain('/api/v2/genomic-selection/g-matrix')
    expect(requestedUrls).not.toContain('/api/v2/genomic-selection/gblup')

    // GEBVs render in the table; mean is a presentation average of them.
    await waitFor(() => {
      expect(screen.getByText('+1.250')).toBeInTheDocument()
      expect(screen.getByText('0.38')).toBeInTheDocument()
    })
  })
})
