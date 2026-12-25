/**
 * reevuThreadStore — multi-thread state for REEVU chat (Phase 1 revamp).
 *
 * Owns threads + the active thread id. Message *logic* (streaming, retry,
 * attachments, voice) stays in `useReevuChat`, which reads/writes the active
 * thread's messages through this store so the full-page chat and the REEVU
 * sidebar panel share one conversation state.
 *
 * Authenticated threads are keyed by user, tenant and organization. Legacy
 * browser keys have no owner and are never imported into authenticated scopes.
 * Private tool turns and file results stay in memory.
 */

import { create } from 'zustand'
import { persistReevuMessages } from '@/lib/reevu-local-state'
import type { ReevuMessage } from './useReevuChat'

export type ReevuThreadStatus = 'regular' | 'archived'

export interface ReevuThread {
  id: string
  title: string
  titleCustomized?: boolean
  status: ReevuThreadStatus
  createdAt: number
  updatedAt: number
  messages: ReevuMessage[]
}

export interface ReevuThreadStoreState {
  owner: string
  closeScope: () => void
  openScope: (owner: string, initialMessage: ReevuMessage) => void
  threads: ReevuThread[]
  activeThreadId: string | null
  // actions
  replaceAllWithSingleThread: (messages: ReevuMessage[]) => void
  setThreadMessages: (
    threadId: string,
    updater: (previous: ReevuMessage[]) => ReevuMessage[],
  ) => void
  createThread: (initialMessages?: ReevuMessage[]) => string
  switchThread: (threadId: string) => void
  renameThread: (threadId: string, title: string) => void
  archiveThread: (threadId: string) => void
  unarchiveThread: (threadId: string) => void
  deleteThread: (threadId: string) => void
}

const THREADS_STORAGE_KEY = 'reevu_threads_v1'
const MAX_PERSISTED_MESSAGES_PER_THREAD = 100
const DEFAULT_THREAD_TITLE = 'New conversation'
const PERSIST_DEBOUNCE_MS = 250

function createThreadId(): string {
  return `reevu-thread-${Date.now()}-${Math.random().toString(36).slice(2, 9)}`
}

export function deriveReevuThreadTitle(messages: ReevuMessage[]): string {
  const firstUser = messages.find(
    (message) => message.role === 'user' && !message.metadata?.request_only && message.content.trim().length > 0,
  )
  if (!firstUser) return DEFAULT_THREAD_TITLE
  const collapsed = firstUser.content.replace(/\s+/g, ' ').trim()
  return collapsed.length > 60 ? `${collapsed.slice(0, 57)}…` : collapsed
}

function reviveThread(raw: unknown): ReevuThread | null {
  if (!raw || typeof raw !== 'object') return null
  const thread = raw as Partial<ReevuThread> & { messages?: Array<ReevuMessage & { timestamp: Date | string }> }
  if (typeof thread.id !== 'string' || !Array.isArray(thread.messages)) return null
  return {
    id: thread.id,
    title: typeof thread.title === 'string' && thread.title ? thread.title : DEFAULT_THREAD_TITLE,
    titleCustomized: thread.titleCustomized === true,
    status: thread.status === 'archived' ? 'archived' : 'regular',
    createdAt: typeof thread.createdAt === 'number' ? thread.createdAt : Date.now(),
    updatedAt: typeof thread.updatedAt === 'number' ? thread.updatedAt : Date.now(),
    messages: thread.messages.map((message) => ({
      ...message,
      timestamp: message.timestamp instanceof Date ? message.timestamp : new Date(message.timestamp),
    })),
  }
}

function loadStoredThreads(key: string): { threads: ReevuThread[]; activeThreadId: string | null } {
  try {
    const raw = localStorage.getItem(key)
    if (!raw) return { threads: [], activeThreadId: null }
    const parsed = JSON.parse(raw) as { threads?: unknown[]; activeThreadId?: unknown }
    const threads = (Array.isArray(parsed.threads) ? parsed.threads : [])
      .map(reviveThread)
      .filter((thread): thread is ReevuThread => thread !== null)
    const activeThreadId =
      typeof parsed.activeThreadId === 'string' &&
      threads.some((thread) => thread.id === parsed.activeThreadId)
        ? parsed.activeThreadId
        : (threads.find((thread) => thread.status === 'regular')?.id ?? null)
    return { threads, activeThreadId }
  } catch {
    return { threads: [], activeThreadId: null }
  }
}

function storageKey(owner: string) {
  return owner ? `${THREADS_STORAGE_KEY}:${owner}` : THREADS_STORAGE_KEY
}

export function reusableMessages(messages: ReevuMessage[]) {
  return messages.filter(message => !message.metadata?.request_only && !message.metadata?.tool_results)
}

function persistThreads(state: Pick<ReevuThreadStoreState, 'threads' | 'activeThreadId' | 'owner'>): void {
  if (state.owner.startsWith('temporary:')) return
  try {
    const serializedThreads = state.threads.map((thread) => ({
      ...thread,
      messages: reusableMessages(thread.messages).slice(-MAX_PERSISTED_MESSAGES_PER_THREAD),
    }))
    localStorage.setItem(
      storageKey(state.owner),
      JSON.stringify({ threads: serializedThreads, activeThreadId: state.activeThreadId }),
    )
    const active = state.threads.find((thread) => thread.id === state.activeThreadId)
    if (active && !state.owner) {
      // Dual-write the legacy single-conversation key (rollback safety).
      persistReevuMessages(reusableMessages(active.messages))
    }
  } catch {
    // Persistence is a convenience layer; chat keeps working in memory.
  }
}



export const useReevuThreadStore = create<ReevuThreadStoreState>()((set, get) => ({
  owner: '',
  threads: [],
  activeThreadId: null,
  closeScope: () => {
    const current = get()
    if (!current.owner) return
    persistThreads(current)
    set({ owner: '', threads: [], activeThreadId: null })
  },
  openScope: (owner, initialMessage) => {
    const current = get()
    if (owner === current.owner && current.activeThreadId) return
    if (current.owner) persistThreads(current)
    const stored = loadStoredThreads(storageKey(owner))
    set({ owner, ...stored })
    if (!stored.activeThreadId) get().createThread([initialMessage])
  },

  replaceAllWithSingleThread: (messages) => {
    const now = Date.now()
    const thread: ReevuThread = {
      id: createThreadId(),
      title: deriveReevuThreadTitle(messages),
      status: 'regular',
      createdAt: now,
      updatedAt: now,
      messages,
    }
    set({ threads: [thread], activeThreadId: thread.id })
    // Flush synchronously so a second hook mounting in the same tick sees the
    // persisted key and does not re-seed over this thread.
    persistThreads(get())
  },

  setThreadMessages: (threadId, updater) => {
    const now = Date.now()
    set((state) => ({
      threads: state.threads.map((thread) => {
        if (thread.id !== threadId) return thread
        const messages = updater(thread.messages)
        return {
          ...thread,
          messages,
          updatedAt: now,
          title: thread.titleCustomized ? thread.title : deriveReevuThreadTitle(messages),
        }
      }),
    }))
  },

  createThread: (initialMessages = []) => {
    const now = Date.now()
    const thread: ReevuThread = {
      id: createThreadId(),
      title: deriveReevuThreadTitle(initialMessages),
      status: 'regular',
      createdAt: now,
      updatedAt: now,
      messages: initialMessages,
    }
    set((state) => ({ threads: [...state.threads, thread], activeThreadId: thread.id }))
    return thread.id
  },

  switchThread: (threadId) => {
    if (get().threads.some((thread) => thread.id === threadId)) {
      set({ activeThreadId: threadId })
    }
  },

  renameThread: (threadId, title) => {
    const trimmed = title.replace(/\s+/g, ' ').trim()
    if (!trimmed) return
    set((state) => ({
      threads: state.threads.map((thread) =>
        thread.id === threadId ? { ...thread, title: trimmed, titleCustomized: true } : thread,
      ),
    }))
  },

  archiveThread: (threadId) => {
    const state = get()
    const target = state.threads.find((thread) => thread.id === threadId)
    if (!target || target.status === 'archived') return
    const threads = state.threads.map((thread) =>
      thread.id === threadId ? { ...thread, status: 'archived' as const } : thread,
    )
    let { activeThreadId } = state
    if (activeThreadId === threadId) {
      const fallback = [...threads]
        .filter((thread) => thread.status === 'regular')
        .sort((a, b) => b.updatedAt - a.updatedAt)[0]
      activeThreadId = fallback?.id ?? null
    }
    set({ threads, activeThreadId })
  },

  unarchiveThread: (threadId) => {
    set((state) => ({
      threads: state.threads.map((thread) =>
        thread.id === threadId ? { ...thread, status: 'regular' as const } : thread,
      ),
    }))
  },

  deleteThread: (threadId) => {
    const state = get()
    if (!state.threads.some((thread) => thread.id === threadId)) return
    const threads = state.threads.filter((thread) => thread.id !== threadId)
    let { activeThreadId } = state
    if (activeThreadId === threadId) {
      const fallback = [...threads]
        .filter((thread) => thread.status === 'regular')
        .sort((a, b) => b.updatedAt - a.updatedAt)[0]
      activeThreadId = fallback?.id ?? null
    }
    set({ threads, activeThreadId })
  },
}))

// Debounced persistence: streaming patches many times per second; localStorage
// writes trail by a few hundred ms instead of running on every chunk.
let persistTimer: ReturnType<typeof setTimeout> | null = null
useReevuThreadStore.subscribe((state) => {
  if (persistTimer) clearTimeout(persistTimer)
  if (!state.owner && !state.threads.length) return
  persistTimer = setTimeout(() => {
    persistTimer = null
    persistThreads(state)
  }, PERSIST_DEBOUNCE_MS)
})
