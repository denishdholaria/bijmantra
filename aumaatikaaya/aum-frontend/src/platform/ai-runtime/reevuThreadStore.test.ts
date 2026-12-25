import { beforeEach, describe, expect, it } from 'vitest'

import type { ReevuMessage } from './useReevuChat'
import { deriveReevuThreadTitle, useReevuThreadStore } from './reevuThreadStore'

function message(role: ReevuMessage['role'], content: string, id: string): ReevuMessage {
  return { id, role, content, timestamp: new Date(1700000000000) }
}

beforeEach(() => {
  localStorage.clear()
  useReevuThreadStore.setState({ threads: [], activeThreadId: null })
})

describe('deriveReevuThreadTitle', () => {
  it('uses the first user message, collapsed and truncated', () => {
    expect(
      deriveReevuThreadTitle([
        message('assistant', 'Hello!', 'g1'),
        message('user', '  Plan\n a   field trial for rabi season  ', 'u1'),
      ]),
    ).toBe('Plan a field trial for rabi season')
  })

  it('falls back when there is no user message', () => {
    expect(deriveReevuThreadTitle([message('assistant', 'Hello!', 'g1')])).toBe('New conversation')
    expect(deriveReevuThreadTitle([])).toBe('New conversation')
  })
})

describe('reevuThreadStore', () => {
  it('seeds a single active thread from the legacy conversation and dual-writes storage', () => {
    useReevuThreadStore.getState().replaceAllWithSingleThread([
      message('assistant', 'Hello!', 'g1'),
      message('user', 'Compare these plots', 'u1'),
    ])

    const state = useReevuThreadStore.getState()
    expect(state.threads).toHaveLength(1)
    expect(state.activeThreadId).toBe(state.threads[0].id)
    expect(state.threads[0].title).toBe('Compare these plots')

    const persisted = JSON.parse(localStorage.getItem('reevu_threads_v1') ?? 'null')
    expect(persisted.threads).toHaveLength(1)
    expect(persisted.activeThreadId).toBe(state.activeThreadId)
    // Rollback safety: legacy single-conversation key mirrors the active thread.
    const legacy = JSON.parse(localStorage.getItem('reevu_conversation_history') ?? 'null')
    expect(legacy.map((entry: { id: string }) => entry.id)).toEqual(['g1', 'u1'])
  })

  it('creates and switches threads, updating only the target thread', () => {
    const store = useReevuThreadStore.getState()
    store.replaceAllWithSingleThread([message('user', 'First thread', 'u1')])
    const firstId = useReevuThreadStore.getState().activeThreadId as string

    const secondId = store.createThread([message('assistant', 'Hello!', 'g2')])
    expect(useReevuThreadStore.getState().activeThreadId).toBe(secondId)

    store.setThreadMessages(secondId, (previous) => [
      ...previous,
      message('user', 'Second thread question', 'u2'),
    ])
    const state = useReevuThreadStore.getState()
    expect(state.threads.find((thread) => thread.id === firstId)?.messages).toHaveLength(1)
    expect(state.threads.find((thread) => thread.id === secondId)?.messages).toHaveLength(2)
    expect(state.threads.find((thread) => thread.id === secondId)?.title).toBe('Second thread question')

    store.switchThread(firstId)
    expect(useReevuThreadStore.getState().activeThreadId).toBe(firstId)
  })

  it('does not overwrite a customized title when messages change', () => {
    const store = useReevuThreadStore.getState()
    store.replaceAllWithSingleThread([message('user', 'Original question', 'u1')])
    const threadId = useReevuThreadStore.getState().activeThreadId as string

    store.renameThread(threadId, 'My breeding plan')
    store.setThreadMessages(threadId, (previous) => [
      ...previous,
      message('user', 'Another question', 'u2'),
    ])

    expect(useReevuThreadStore.getState().threads[0].title).toBe('My breeding plan')
  })

  it('falls back to another regular thread when the active thread is archived or deleted', () => {
    const store = useReevuThreadStore.getState()
    store.replaceAllWithSingleThread([message('user', 'Keep me', 'u1')])
    const firstId = useReevuThreadStore.getState().activeThreadId as string
    const secondId = store.createThread([message('user', 'Archive me', 'u2')])

    store.archiveThread(secondId)
    let state = useReevuThreadStore.getState()
    expect(state.activeThreadId).toBe(firstId)
    expect(state.threads.find((thread) => thread.id === secondId)?.status).toBe('archived')

    store.switchThread(secondId)
    store.deleteThread(secondId)
    state = useReevuThreadStore.getState()
    expect(state.threads.map((thread) => thread.id)).toEqual([firstId])
    expect(state.activeThreadId).toBe(firstId)
  })
})
