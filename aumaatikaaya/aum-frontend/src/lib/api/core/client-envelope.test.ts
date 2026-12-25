import { afterEach, describe, expect, it, vi } from 'vitest'

import { ApiClientCore } from './client'

const fetchMock = vi.fn()
vi.stubGlobal('fetch', fetchMock)

afterEach(() => {
  fetchMock.mockReset()
})

function okJson(body: unknown) {
  return {
    ok: true,
    status: 200,
    headers: { get: () => null },
    json: async () => body,
    text: async () => JSON.stringify(body),
  }
}

describe('ApiClientCore envelope methods', () => {
  it('GETs an enveloped response', async () => {
    const client = new ApiClientCore('http://example.test')
    fetchMock.mockResolvedValue(okJson({ data: [{ id: 1 }], pagination: { total: 1, limit: 10, offset: 0, next_cursor: null } }))

    const response = await client.getEnvelope<{ id: number }[]>('/api/v2/programs')

    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit]
    expect(url).toBe('http://example.test/api/v2/programs')
    expect(init.method).toBe('GET')
    expect(response.data).toEqual([{ id: 1 }])
    expect(response.pagination?.total).toBe(1)
  })

  it('POSTs and returns an enveloped response', async () => {
    const client = new ApiClientCore('http://example.test')
    fetchMock.mockResolvedValue(okJson({ data: { id: 2 }, pagination: null }))

    const response = await client.postEnvelope<{ id: number }>('/api/v2/programs', { name: 'P1' })

    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit]
    expect(url).toBe('http://example.test/api/v2/programs')
    expect(init.method).toBe('POST')
    expect(JSON.parse(init.body as string)).toEqual({ name: 'P1' })
    expect(response.data).toEqual({ id: 2 })
  })
})