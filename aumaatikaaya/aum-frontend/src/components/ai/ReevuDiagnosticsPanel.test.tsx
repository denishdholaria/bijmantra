import { afterEach, describe, expect, it, vi } from 'vitest'
import { render, screen, waitFor } from '@testing-library/react'

import { ReevuDiagnosticsPanel } from './ReevuDiagnosticsPanel'

const fetchMock = vi.fn()
vi.stubGlobal('fetch', fetchMock)

afterEach(() => {
  fetchMock.mockReset()
})

function okJson(body: unknown) {
  return { ok: true, status: 200, headers: { get: () => null }, json: async () => body, text: async () => JSON.stringify(body) }
}

describe('ReevuDiagnosticsPanel', () => {
  it('renders diagnostics', async () => {
    fetchMock.mockResolvedValue(okJson({ provider: { status: 'ok' }, tools: { count: 2, names: ['a', 'b'] }, stores: { conversations: 1, messages: 2, case_files: 0, run_events: 0, todos: 0 }, guidance_root: '.' }))

    render(<ReevuDiagnosticsPanel />)

    await waitFor(() => expect(screen.getByText(/Provider: ok/)).toBeTruthy())
    expect(screen.getByText(/Tools: 2/)).toBeTruthy()
  })
})