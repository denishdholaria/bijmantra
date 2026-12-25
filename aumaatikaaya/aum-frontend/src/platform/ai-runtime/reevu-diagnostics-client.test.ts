import { afterEach, describe, expect, it, vi } from 'vitest'

import { ApiClientCore } from '@/lib/api/core/client'
import {
  createReevuSession,
  getReevuDiagnostics,
  listReevuSessions,
  switchReevuSession,
} from './reevu-diagnostics-client'

const fetchMock = vi.fn()
vi.stubGlobal('fetch', fetchMock)

afterEach(() => {
  fetchMock.mockReset()
})

function okJson(body: unknown) {
  return { ok: true, status: 200, headers: { get: () => null }, json: async () => body, text: async () => JSON.stringify(body) }
}

describe('REEVU diagnostics client', () => {
  it('loads diagnostics', async () => {
    const client = new ApiClientCore('http://example.test')
    fetchMock.mockResolvedValue(okJson({ provider: { status: 'ok' }, tools: { count: 1, names: ['program_query'] }, stores: { conversations: 0, messages: 0, case_files: 0, run_events: 0, todos: 0 }, guidance_root: '.' }))

    const diagnostics = await getReevuDiagnostics(client)

    expect(diagnostics.provider.status).toBe('ok')
    expect(diagnostics.tools.count).toBe(1)
  })

  it('lists, creates, and switches sessions', async () => {
    const client = new ApiClientCore('http://example.test')
    fetchMock
      .mockResolvedValueOnce(okJson([]))
      .mockResolvedValueOnce(okJson({ id: 's1', user_id: 'u1', created_at: 1 }))
      .mockResolvedValueOnce(okJson({ id: 's1', user_id: 'u1', created_at: 1 }))

    await listReevuSessions(client)
    await createReevuSession(client)
    await switchReevuSession(client, 's1')

    const methods = fetchMock.mock.calls.map((call) => (call[1] as RequestInit).method)
    expect(methods).toEqual(['GET', 'POST', 'POST'])
  })
})