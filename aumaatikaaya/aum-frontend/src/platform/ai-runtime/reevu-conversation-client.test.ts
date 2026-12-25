import { afterEach, describe, expect, it, vi } from 'vitest'

import { ApiClientCore } from '@/lib/api/core/client'
import {
  getReevuReadState,
  loadReevuMessages,
  markReevuConversationRead,
  markReevuConversationUnread,
} from './reevu-conversation-client'
import {
  mergeReevuMessagePage,
  toReevuMessageState,
} from './reevu-message-state'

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

describe('REEVU conversation client', () => {
  it('loads the first page without cursor params', async () => {
    const client = new ApiClientCore('http://example.test')
    fetchMock.mockResolvedValue(okJson([{ id: 'm1', conversation_id: 'c1', role: 'user', content: 'hi' }]))

    const page = await loadReevuMessages(client, 'c1', { limit: 2 })

    const [url] = fetchMock.mock.calls[0] as [string, RequestInit]
    expect(url).toBe('http://example.test/api/v2/reevu/conversations/c1/messages?limit=2')
    expect(page.messages).toHaveLength(1)
    expect(page.nextCursor).toBeNull()
  })

  it('uses cursor and limit params for subsequent pages', async () => {
    const client = new ApiClientCore('http://example.test')
    fetchMock.mockResolvedValue(okJson([
      { id: 'm2', conversation_id: 'c1', role: 'assistant', content: 'hello' },
      { id: 'm3', conversation_id: 'c1', role: 'assistant', content: 'again' },
    ]))

    const page = await loadReevuMessages(client, 'c1', { cursor: 'm1', limit: 2 })

    const [url] = fetchMock.mock.calls[0] as [string, RequestInit]
    expect(url).toBe('http://example.test/api/v2/reevu/conversations/c1/messages?cursor=m1&limit=2')
    expect(page.nextCursor).toBe('m3')
  })

  it('reads and updates conversation read state', async () => {
    const client = new ApiClientCore('http://example.test')
    fetchMock
      .mockResolvedValueOnce(okJson({ conversation_id: 'c1', last_read_message_id: null, first_unread_message_id: 'm1', unread_count: 1 }))
      .mockResolvedValueOnce(okJson({ conversation_id: 'c1', last_read_message_id: 'm1', first_unread_message_id: null, unread_count: 0 }))
      .mockResolvedValueOnce(okJson({ conversation_id: 'c1', last_read_message_id: null, first_unread_message_id: 'm1', unread_count: 1 }))

    const initial = await getReevuReadState(client, 'c1')
    const read = await markReevuConversationRead(client, 'c1')
    const unread = await markReevuConversationUnread(client, 'c1')

    expect(initial.unread_count).toBe(1)
    expect(read.unread_count).toBe(0)
    expect(unread.unread_count).toBe(1)

    const methods = fetchMock.mock.calls.map((call) => (call[1] as RequestInit).method)
    expect(methods).toEqual(['GET', 'POST', 'POST'])
  })
})

describe('REEVU message state pagination helpers', () => {
  it('converts backend messages and merges pages without duplicates', () => {
    const first = toReevuMessageState({ id: 'm1', conversation_id: 'c1', role: 'user', content: 'hi' })
    const merged = mergeReevuMessagePage([first], {
      messages: [
        { id: 'm1', conversation_id: 'c1', role: 'user', content: 'hi' },
        { id: 'm2', conversation_id: 'c1', role: 'assistant', content: 'hello' },
      ],
    })

    expect(merged).toHaveLength(2)
    expect(merged[1]).toMatchObject({ id: 'm2', role: 'assistant', content: 'hello' })
  })

  it('uses the same merge helper from reevu-message-state', () => {
    const merged = mergeReevuMessagePage([], {
      messages: [{ id: 'm1', conversation_id: 'c1', role: 'user', content: 'hi' }],
    })
    expect(merged).toHaveLength(1)
  })
})